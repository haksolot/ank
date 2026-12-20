#!/usr/bin/env python3
"""What every read verb asks git and spends in system resources, counted
(TASK-14384a44d91d).

    python3 bench/git-cost/measure.py <repo> <work-dir> [--ank PATH] [--rev REV]

Clones <repo> at --rev under <work-dir>, a directory the caller names and that
must be empty or absent, with its refs/ank/* (claims, proofs) fetched too, so
the clone answers the coordination plane as the repository does. With a warm
index it runs each read verb, once to warm and then --reps times, in two
passes:

  plain    ank as it is, GIT_TRACE at an absolute path: the git processes and
           their argv as GIT_TRACE prints them; ank's own peak resident memory
           (VmHWM) and bytes and read calls (/proc/<pid>/io, which includes
           the children it reaped), read at ank's exit; wall milliseconds, a
           ratio between rows and never a bound
  recorded the same, with a `git` first on PATH that runs the real git as its
           child and records, per git process, its argv, the stdin ank handed
           it, its exit, its own VmHWM and its own /proc/<pid>/io, read at its
           exit. The shim is a process of its own, so this pass's wall and
           ank-side counts are never reported; only the git children's.

Both read a process's accounting at a ptrace exit stop (PTRACE_O_TRACEEXIT,
through ctypes): the moment after it has finished and before its memory is
torn down, so VmHWM is the peak of that process alone. wait4's ru_maxrss is
not used, because Linux charges a child with the resident size of the parent
that spawned it (measured: `true` spawned by a 300 MB python reports 316 MB).

It prints, per verb, one row per git process: the argv, and the question it
answers (QUESTIONS below, a pattern per call; `?` for a call no pattern
names), with the objects asked on stdin when there were any; then one table,
per verb: git processes, ank's peak RSS, the sum of its git children's peak
RSS, bytes and read calls of ank alone (its own accounting less the recorded
git sum) and of its git children, wall ms, and wall as a multiple of show <id>.

Standard library only, outside the cargo workspace, and never run in CI: it
measures one machine, and its numbers are kept in the task's log. /proc
accounting is Linux only; elsewhere those cells print `-`.
"""

import argparse
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time

# ------------------------------------------------------------- questions

# (pattern over the argv after `git`, the question that call answers). The
# first match names the row; order matters where patterns overlap.
QUESTIONS = [
    (r"^version$", "which git is this, and is it new enough (the version gate)"),
    (
        r"^rev-parse --path-format=absolute --git-dir --git-common-dir --show-toplevel$",
        "where are this checkout's git dir, common dir and top level",
    ),
    (r"^rev-parse --is-shallow-repository$", "is the history shallow, so incomplete"),
    (r"^rev-parse --verify --quiet HEAD\^\{commit\}$", "the commit HEAD points at, if any"),
    (r"^rev-parse --verify --quiet ([0-9a-f]{40})\^\{commit\}$", "whether {0} names a commit"),
    (r"^rev-parse --verify --quiet (\S+)\^\{commit\}$", "the commit the default branch {0} points at, if any"),
    (r"^symbolic-ref --quiet HEAD$", "which branch is checked out"),
    (r"^symbolic-ref --quiet refs/remotes/origin/HEAD$", "which branch is origin's default"),
    (r"^config --get-regexp \^remote", "the url and fetch specs of the origin and ank remotes"),
    (r"^config --get-regexp \^gpg", "the gpg.* settings: which signature format and program verify a ratification"),
    (r"^for-each-ref --format=%\(refname\)%09%\(objectname\) refs/ank/$", "every refs/ank/* ref and the object it names"),
    (r"^for-each-ref ", "the refs matching a pattern and the objects they name"),
    (r"^cat-file --batch$", "the contents of the objects named on stdin"),
    (r"^cat-file --batch-command$", "the contents of the objects named on stdin, one session"),
    (r"^cat-file -p (\S+)$", "the contents of {0}"),
    (r"^ls-files -z --cached --others --exclude-standard$", "every tracked or untracked, not ignored, file of the work tree"),
    (r"^ls-files -z --deleted$", "the tracked files deleted from the work tree"),
    (r"^hash-object --stdin-paths$", "the blob id of each path on stdin, as git would store it"),
    (r"^rev-list --all$", "every commit reachable from any ref"),
    (r"^rev-list HEAD -- ", "the commits that touched paths no longer present (dead-scope history)"),
    (r"^rev-list --full-history --format=", "every commit's id, dates, subject and body (the ratification walk)"),
    (r"^diff-tree --stdin -r -M -z --name-status$", "what each commit on stdin changed, renames followed"),
    (r"^merge-base (\S+) HEAD$", "where this branch forked from {0}"),
]


def question_of(args):
    """The question a git argv (the words after `git`) answers, or `?`."""
    line = " ".join(args)
    for pat, q in QUESTIONS:
        m = re.search(pat, line)
        if m:
            return q.format(*m.groups())
    return "?"


# ---------------------------------------------------------------- parsing


def trace_argv(text):
    """The git processes in a GIT_TRACE file, in order, each as the argv
    after `git` (a list of words). A built-in announces itself once with
    `trace: built-in: git ...`; an external command is announced by the
    `trace: exec: git-foo ...` line of the git that starts it."""
    out = []
    for l in text.splitlines():
        for marker in (" trace: built-in: ", " trace: exec: "):
            i = l.find(marker)
            if i < 0:
                continue
            try:
                words = shlex.split(l[i + len(marker) :])
            except ValueError:
                words = l[i + len(marker) :].split()
            if words and words[0] == "git":
                words = words[1:]
            elif words and words[0].startswith("git-"):
                words = [words[0][4:], *words[1:]]
            out.append(words)
            break
    return out


def trace_line(args):
    """An argv as GIT_TRACE prints it: `git` and shell-quoted words."""
    return " ".join(["git", *(shlex.quote(a) for a in args)])


def pair_records(argvs, records):
    """Pair the plain pass's argv with the recorded pass's records: same argv,
    in order of appearance. A record left unpaired (the passes differed) is
    reported apart rather than forced onto a row."""
    left = list(records)
    rows = []
    for a in argvs:
        hit = next((r for r in left if same_call(a, r["argv"])), None)
        if hit is not None:
            left.remove(hit)
        rows.append((a, hit))
    return rows, left


def stdin_summary(text, kinds=None, limit=3):
    """What a git was asked on stdin: the line count, then either the ref
    namespaces the object ids belong to (`kinds`: object id -> namespace),
    when every line is one, or the first lines."""
    lines = [l for l in text.splitlines() if l]
    if not lines:
        return ""
    kinds = kinds or {}
    if all(l in kinds for l in lines):
        counted = {}
        for l in lines:
            counted[kinds[l]] = counted.get(kinds[l], 0) + 1
        return f"{len(lines)} on stdin: " + ", ".join(f"{n} {k}" for k, n in sorted(counted.items()))
    head = ", ".join(lines[:limit])
    more = f" +{len(lines) - limit}" if len(lines) > limit else ""
    return f"{len(lines)} on stdin: {head}{more}"


def ref_kinds(for_each_ref):
    """Object id -> the namespace of the ref naming it, `refs/ank/<kind>/*`,
    from `git for-each-ref --format='%(objectname) %(refname)'`."""
    out = {}
    for l in for_each_ref.splitlines():
        sha, _, name = l.partition(" ")
        parts = name.split("/")
        out.setdefault(sha, "/".join(parts[:3]) + "/*" if len(parts) > 3 else name)
    return out


# ------------------------------------------------------------ accounting

PTRACE_TRACEME, PTRACE_CONT, PTRACE_SETOPTIONS = 0, 7, 0x4200
PTRACE_O_TRACEEXEC, PTRACE_O_TRACEEXIT = 0x10, 0x40
PTRACE_EVENT_EXEC, PTRACE_EVENT_EXIT = 4, 6


def proc_fields(text, keys):
    """`key: value` lines of /proc/<pid>/status or io, as integers (kB for
    status, bytes and counts for io)."""
    out = {}
    for l in text.splitlines():
        k, _, v = l.partition(":")
        if k in keys:
            out[k] = int(v.split()[0])
    return out


def _libc():
    if not sys.platform.startswith("linux"):
        return None
    try:
        import ctypes

        libc = ctypes.CDLL(None, use_errno=True)
        libc.ptrace.argtypes = [ctypes.c_long, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p]
        libc.ptrace.restype = ctypes.c_long
        return libc
    except (OSError, AttributeError):
        return None


def run_accounted(argv, **popen):
    """Run argv to completion and return its exit code, wall ms and, on Linux,
    its own accounting read at its ptrace exit stop: hwm_kb (VmHWM), syscr and
    rchar (/proc/<pid>/io: its threads and the children it reaped). Elsewhere,
    or where ptrace is refused, those are None."""
    libc = _libc()
    t0 = time.perf_counter()
    if libc is None:
        code = subprocess.run(argv, **popen).returncode
        return {"exit": code, "ms": (time.perf_counter() - t0) * 1000, "hwm_kb": None, "syscr": None, "rchar": None}
    child = subprocess.Popen(argv, preexec_fn=lambda: libc.ptrace(PTRACE_TRACEME, 0, None, None), **popen)
    pid = child.pid
    got = {"hwm_kb": None, "syscr": None, "rchar": None}
    _, st = os.waitpid(pid, 0)  # the stop at exec
    if os.WIFSTOPPED(st):
        libc.ptrace(PTRACE_SETOPTIONS, pid, None, PTRACE_O_TRACEEXIT | PTRACE_O_TRACEEXEC)
        libc.ptrace(PTRACE_CONT, pid, None, None)
        while True:
            _, st = os.waitpid(pid, 0)
            if not os.WIFSTOPPED(st):
                break
            event = st >> 16
            if event == PTRACE_EVENT_EXIT:
                try:
                    with open(f"/proc/{pid}/status") as f:
                        got["hwm_kb"] = proc_fields(f.read(), {"VmHWM"}).get("VmHWM")
                    with open(f"/proc/{pid}/io") as f:
                        io = proc_fields(f.read(), {"syscr", "rchar"})
                    got.update(io)
                except OSError:
                    pass
                libc.ptrace(PTRACE_CONT, pid, None, None)
            elif event:
                libc.ptrace(PTRACE_CONT, pid, None, None)
            else:
                # a signal for the tracee (SIGCHLD from a git it reaps): hand it on
                libc.ptrace(PTRACE_CONT, pid, None, os.WSTOPSIG(st))
    ms = (time.perf_counter() - t0) * 1000
    child.returncode = os.waitstatus_to_exitcode(st)
    return {"exit": child.returncode, "ms": ms, **got}


# ---------------------------------------------------------------- the shim

SHIM = r'''#!{python} -I
# Records one git process for bench/git-cost/measure.py, then exits as it did.
import json, os, subprocess, sys, threading
sys.path.insert(0, {here!r})
from measure import run_accounted

fed = {{"n": 0, "head": b""}}
HEAD = 1 << 20  # the stdin kept per git, enough for every object a verb names
r, w = os.pipe()

def feed():
    # ank's stdin for this git, forwarded as it comes and recorded
    try:
        while True:
            chunk = os.read(0, 65536)
            if not chunk:
                break
            fed["n"] += len(chunk)
            if len(fed["head"]) < HEAD:
                fed["head"] += chunk[: HEAD - len(fed["head"])]
            os.write(w, chunk)
    except OSError:
        pass
    os.close(w)

threading.Thread(target=feed, daemon=True).start()
rec = run_accounted([os.environ["BENCH_GIT_REAL"], *sys.argv[1:]], stdin=r)
rec.update(argv=sys.argv[1:], stdin=fed["head"].decode("utf-8", "replace"), stdin_bytes=fed["n"])
fd = os.open(os.environ["BENCH_GIT_RECORD"], os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
os.write(fd, (json.dumps(rec) + "\n").encode())
os.close(fd)
os._exit(rec["exit"] if rec["exit"] >= 0 else 128 - rec["exit"])
'''


def write_shim(directory, python):
    os.makedirs(directory, exist_ok=True)
    path = os.path.join(directory, "git")
    with open(path, "w") as f:
        f.write(SHIM.format(python=python, here=os.path.dirname(os.path.abspath(__file__))))
    os.chmod(path, 0o755)
    return path


def same_call(trace_args, shim_args):
    """GIT_TRACE prints `git --version` as `git version`."""
    norm = lambda a: ["version", *a[1:]] if a[:1] == ["--version"] else list(a)
    return norm(trace_args) == norm(shim_args)


# ---------------------------------------------------------------- running


def git(cwd, *args):
    subprocess.run(["git", *args], cwd=cwd, check=True, stdout=subprocess.DEVNULL)


def base_env():
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("GIT_TRACE", "ANK_INDEX_", "ANK_TRACE_", "ANK_GUARD", "BENCH_GIT_"))
    }
    env["ANK_AGENT"] = "bench/git-cost"
    env["NO_COLOR"] = "1"
    return env


def read(p):
    try:
        with open(p, encoding="utf-8", errors="replace") as f:
            return f.read()
    except FileNotFoundError:
        return ""


class Runner:
    def __init__(self, ank, work, real_git, extra_env=None):
        self.ank = ank
        self.traces = os.path.join(work, "traces")
        os.makedirs(self.traces, exist_ok=True)
        self.shim_dir = os.path.join(work, "shim")
        write_shim(self.shim_dir, sys.executable)
        self.real_git = real_git
        self.extra_env = extra_env or {}

    def once(self, cwd, argv, recorded=False):
        trace = os.path.join(self.traces, "git")
        record = os.path.join(self.traces, "record")
        refreshed = os.path.join(self.traces, "refreshed")
        for p in (trace, record, refreshed):
            if os.path.exists(p):
                os.remove(p)
        env = base_env()
        env.update(self.extra_env)
        env["GIT_TRACE"] = trace
        env["ANK_INDEX_REFRESHED"] = refreshed
        if recorded:
            env["PATH"] = self.shim_dir + os.pathsep + env.get("PATH", "")
            env["BENCH_GIT_REAL"] = self.real_git
            env["BENCH_GIT_RECORD"] = record
        out = os.path.join(self.traces, "stdout")
        with open(out, "wb") as so, open(out + ".err", "wb") as se:
            got = run_accounted(
                [self.ank, *argv], cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=so, stderr=se
            )
        hashed = sum(
            int(f.split("=", 1)[1])
            for l in read(refreshed).splitlines()
            for f in l.split()
            if f.startswith("hashed=")
        )
        row = dict(got, argv=trace_argv(read(trace)), hashed=hashed, stdout=read(out))
        if recorded:
            row["records"] = [json.loads(l) for l in read(record).splitlines() if l.strip()]
        return row

    def measure(self, cwd, argv, reps):
        """Warm until two runs start the same git processes (at most five),
        then `reps` plain runs and `reps` recorded ones. Counts from the last
        run of each pass, flagged when the argv varied between them; wall the
        best of the plain runs; peaks the largest seen."""
        prev = self.once(cwd, argv)["argv"]
        for _ in range(4):
            cur = self.once(cwd, argv)["argv"]
            if cur == prev:
                break
            prev = cur
        plain = [self.once(cwd, argv) for _ in range(reps)]
        rec = [self.once(cwd, argv, recorded=True) for _ in range(reps)]
        row = dict(plain[-1])
        row["ms"] = min(r["ms"] for r in plain)
        peaks = [r["hwm_kb"] for r in plain if r["hwm_kb"] is not None]
        row["hwm_kb"] = max(peaks) if peaks else None
        row["varied"] = any(r["argv"] != plain[0]["argv"] for r in plain + rec)
        row["hashed"] = max(r["hashed"] for r in plain)
        paired, left = pair_records(row["argv"], rec[-1]["records"])
        row["calls"] = paired
        row["unpaired"] = left
        for k in ("hwm_kb", "syscr", "rchar"):
            vals = [r.get(k) if r else None for _, r in paired]
            row["git_" + k] = None if any(v is None for v in vals) else sum(vals)
        row["git_peak_kb"] = max((r["hwm_kb"] or 0 for _, r in paired if r), default=0)
        for k in ("syscr", "rchar"):
            if row.get(k) is not None and row.get("git_" + k) is not None:
                row["ank_" + k] = row[k] - row["git_" + k]
        return row


def clone(repo, rev, dest):
    git(None, "clone", "--quiet", "--no-hardlinks", "--no-checkout", repo, dest)
    git(dest, "fetch", "--quiet", "origin", "+refs/ank/*:refs/ank/*")
    git(dest, "checkout", "--quiet", "-B", "main", rev)
    git(dest, "update-ref", "refs/remotes/origin/main", rev)
    # the measured commit is main's, wherever <repo>'s HEAD points
    git(dest, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main")
    git(dest, "config", "commit.gpgsign", "false")
    git(dest, "config", "user.name", "bench")
    git(dest, "config", "user.email", "bench@localhost")


def verbs(a):
    return [
        ("status", ["status"]),
        ("context", ["context"]),
        ("context <path>", ["context", a.path]),
        ("show <id>", ["show", a.id]),
        ("show <id> <id>", ["show", a.id, a.id2]),
        ("find <word>", ["find", a.word]),
        ("recall <question>", ["recall", a.question]),
        ("log <id>", ["log", a.id]),
        ("scope <path>", ["scope", a.path]),
        ("graph", ["graph"]),
        ("check", ["check"]),
    ]


# ---------------------------------------------------------------- output


def fmt(v, unit=1):
    if v is None:
        return "-"
    if isinstance(v, float):
        return f"{v:.0f}"
    if unit != 1:
        return f"{v / unit:.0f}"
    return str(v)


COLUMNS = [
    ("exit", "exit", 1),
    ("git", "git", 1),
    ("ank hwm KB", "hwm_kb", 1),
    ("git hwm KB (sum)", "git_hwm_kb", 1),
    ("git peak KB", "git_peak_kb", 1),
    ("ank syscr", "ank_syscr", 1),
    ("ank KB read", "ank_rchar", 1024),
    ("git syscr", "git_syscr", 1),
    ("git KB read", "git_rchar", 1024),
    ("ms", "ms", 1),
    ("x show", "ratio", 1),
]


def table(rows):
    head = ["verb", *(c[0] for c in COLUMNS)]
    lines = [head]
    for label, r in rows:
        cells = [label + ("*" if r.get("varied") else "") + ("!" if r.get("hashed") else "")]
        for _, key, unit in COLUMNS:
            v = len(r["argv"]) if key == "git" else r.get(key)
            cells.append(f"{v:.2f}" if key == "ratio" and v is not None else fmt(v, unit))
        lines.append(cells)
    w = [max(len(l[i]) for l in lines) for i in range(len(head))]
    return "\n".join(
        "  ".join(c.ljust(w[i]) if i == 0 else c.rjust(w[i]) for i, c in enumerate(l)) for l in lines
    )


def calls_text(name, r, kinds=None, width=120):
    out = [f"== {name}: {len(r['argv'])} git process(es), exit {r['exit']}"]
    for i, (argv, rec) in enumerate(r["calls"], 1):
        line = trace_line(argv)
        if len(line) > width:
            line = line[: width - 3] + "..."
        out.append(f"  {i:2}. {line}")
        res = ""
        if rec:
            res = f"hwm {rec['hwm_kb']} KB, read {rec.get('rchar', '-')} B in {rec.get('syscr', '-')} calls, exit {rec['exit']}"
            asked = stdin_summary(rec.get("stdin", ""), kinds)
            if asked:
                res += f"; {asked}"
        out.append(f"      -> {question_of(argv)}" + (f"  [{res}]" if res else ""))
    for rec in r["unpaired"]:
        out.append(f"  unpaired in the recorded pass: {trace_line(rec['argv'])}")
    return "\n".join(out)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("repo", help="the repository to clone")
    p.add_argument("work", help="a directory to work in; must be empty or absent")
    p.add_argument("--ank", default=shutil.which("ank") or "ank", help="the ank binary (default: on PATH)")
    p.add_argument("--rev", default="HEAD", help="the commit of <repo> to measure (default: HEAD)")
    p.add_argument("--reps", type=int, default=3, help="runs per verb and pass, after one warming run")
    p.add_argument("--id", default="TASK-2e2a2d0f1f97", help="the entity for show and log")
    p.add_argument("--id2", default="ADR-cc65f1388a71", help="the second entity for show <id> <id>")
    p.add_argument("--path", default="crates/ank-cli/src/git.rs", help="the path for context and scope")
    p.add_argument("--word", default="index", help="the query for find")
    p.add_argument("--question", default="how many git processes does a read verb start", help="for recall")
    p.add_argument("--only", help="comma-separated verb labels to run (default: all)")
    p.add_argument(
        "--env", action="append", default=[], metavar="K=V",
        help="set in ank's environment, e.g. to switch a local prototype's mechanism; repeatable",
    )
    p.add_argument("--setup", help="a shell command run in the clone once it is checked out")
    p.add_argument("--json", dest="json_out", help="also write every row to this file")
    p.add_argument("--keep", action="store_true", help="keep the clone")
    a = p.parse_args(argv)

    if os.path.exists(a.work) and os.listdir(a.work):
        p.error(f"{a.work} exists and is not empty; name a fresh work directory")
    os.makedirs(a.work, exist_ok=True)
    work = os.path.abspath(a.work)
    ank = os.path.abspath(a.ank) if os.path.sep in a.ank else shutil.which(a.ank) or a.ank
    real_git = shutil.which("git")
    rev = subprocess.run(
        ["git", "-C", a.repo, "rev-parse", a.rev], check=True, capture_output=True, text=True
    ).stdout.strip()
    version = subprocess.run([ank, "--version"], capture_output=True, text=True).stdout.strip()
    gitv = subprocess.run([real_git, "version"], capture_output=True, text=True).stdout.strip()
    print(f"repo {os.path.abspath(a.repo)} at {rev}")
    print(f"ank {version} ({ank}); {gitv} ({real_git})")
    print(f"platform {sys.platform}, {a.reps} run(s) per verb and pass after warming, wall = best\n")

    extra = dict(kv.split("=", 1) for kv in a.env)
    if extra:
        print("env " + " ".join(f"{k}={v}" for k, v in extra.items()))
    runner = Runner(ank, work, real_git, extra)
    dest = os.path.join(work, "repo")
    vs = verbs(a)
    if a.only:
        keep = set(a.only.split(","))
        vs = [v for v in vs if v[0] in keep]
    rows = []
    try:
        clone(os.path.abspath(a.repo), rev, dest)
        if a.setup:
            subprocess.run(a.setup, shell=True, cwd=dest, check=True)
        runner.once(dest, ["status"])  # builds the index
        kinds = ref_kinds(
            subprocess.run(
                ["git", "for-each-ref", "--format=%(objectname) %(refname)", "refs/ank/"],
                cwd=dest, capture_output=True, text=True, check=True,
            ).stdout
        )
        for name, args in vs:
            r = runner.measure(dest, args, a.reps)
            rows.append((name, r))
            print(calls_text(name, r, kinds))
            sys.stdout.flush()
        ref = dict(rows).get("show <id>")
        for _, r in rows:
            r["ratio"] = r["ms"] / ref["ms"] if ref and ref["ms"] else None
        print()
        print(table(rows))
        print("\n* the git argv varied between runs (the last plain run is shown)")
        print("! a run hashed a file: the index was not warm")
        print("hwm: VmHWM, a process's own peak resident memory; KB read: rchar, bytes asked of read")
        print("calls, page cache included; ank's = its own /proc io less what its git children read.")
        if a.json_out:
            with open(a.json_out, "w") as f:
                json.dump(
                    {"rev": rev, "ank": version, "git": gitv, "verbs": {n: r for n, r in rows}},
                    f,
                    indent=1,
                    default=str,
                )
    finally:
        if not a.keep:
            shutil.rmtree(dest, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
