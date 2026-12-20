#!/usr/bin/env python3
"""What `ank done` costs per verifier, cold and warm, and why each run was not
reused.

    python3 bench/verifier-cost/measure.py [<repo>] --workdir <dir> [options]

<repo> is the repository to measure, this one when omitted. <dir> is a work
directory the caller names: the script never picks one, never uses /tmp, and
points every child's TMPDIR at <dir>/tmp, which it creates.

Everything the script knows about the verifiers it reads from that repository's
.ank/config.yml, through `ank config --list --json`: their names, their inputs,
which are default, proof.reuse_max_age, verifier_jobs and verifier_lock. It
names no verifier of any repository in its text.

It clones the repository into <dir>/clone with refs/ank/* fetched, then points
the clone's origin at a path that does not exist, so nothing ank does there
reaches the repository measured. On the clone's default branch it commits one
throwaway task declaring the default verifiers (`ank new task` with no
--verify), and in a fresh worktree, whose build directory is empty because it
has none, it runs:

    1  ank verify on the unchanged tree, cold
    2  ank verify again on the same content, warm
    3  a one-line edit to a tracked file the inputs of exactly one declared
       verifier match (verifiers reading the whole tree aside), then ank verify;
       the edit is reverted afterwards
    4  ank done on the throwaway task
    5  ank done again, after every registry entry is forged older than
       proof.reuse_max_age
    6  ank done --fresh
    7  a second fresh worktree on the same content, ank done
    8  that second worktree after the same one-line edit, ank done

The task is claimed before every done, never before: steps 1 to 3 see the
tree as committed. Before each claim its file and refs/ank/* are restored to
what they were before the first one, so every done sees the same task file: a
claim rewrites it the same way each time.

For every verifier at every step it prints one row: the step, the verifier,
ran, reused, skipped (ank verify did not select it), not-declared (the task
does not list it), killed (it started, and was stopped when another failed),
unreported (ank stopped reporting at a failure before naming it) or not-run; the reason a run was not reused; the seconds ank
printed for it; the rustc processes it started, counted by a RUSTC_WRAPPER that
logs the ANK_VERIFIER ank sets for every run; and the git processes it started,
attributed through GIT_TRACE2_EVENT with GIT_TRACE2_ENV_VARS=ANK_VERIFIER. Two
more rows per step: "(ank itself)", the processes no verifier started, and
"(step)", the wall seconds this script measured around ank, every rustc, and
every git process counted from GIT_TRACE at an absolute path (one
"trace: built-in:" line per process).

The reason is derived from the registry under <git-common-dir>/ank/runs/, read
before and after the step, never from the scenario: the entry the run wrote,
and what the registry held before for that verifier.

    no-entry                 nothing recorded for this verifier before
    key-changed-whole-tree   an entry under the same definition, other content,
                             for a verifier declaring no inputs or "**"
    key-changed-inputs       the same, for a verifier declaring narrower inputs
    key-changed-definition   entries for this verifier, none under this definition
    expired                  this key's entry passed, older than reuse_max_age
    last-failed              this key's entry did not pass
    fresh                    this key's entry was reusable, and --fresh was given
    verify-never-reuses      this key's entry was reusable; ank verify reuses nothing
    unexplained              this key's entry was reusable and done ran it anyway
    unrecorded               it ran and wrote no entry

Options:

    --commit <rev>          the commit to measure, HEAD of <repo> by default
    --ank <path>            the ank binary, `ank` on PATH by default
    --steps 1,2,...         the steps to run, all eight by default
    --edit <path>           the file step 3 and step 8 edit, instead of the pick
    --set-inputs NAME=G,G   replace a verifier's inputs in the clone before
                            anything runs, committed there (repeatable)
    --label <name>          the name of the table written to <dir>/<name>.tsv
    --compare <tsv>         after the run, compare steps 3 and 8 with a table an
                            earlier run wrote: the runs of the verifiers
                            --set-inputs names (all, when none) that became
                            skipped or reused, and the seconds ank had printed
                            for them there
    --keep                  keep the clone and its worktrees (several GB once
                            built); by default they are removed at the end

Run its tests with `python3 -m unittest discover -s bench/verifier-cost`.
"""

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time

# ---------------------------------------------------------------------------
# Pure parts
# ---------------------------------------------------------------------------

Verifier = collections.namedtuple("Verifier", "name inputs default")
Entry = collections.namedtuple("Entry", "verifier inputs ok exit at")
Row = collections.namedtuple("Row", "step verifier status reason seconds rustc git")


def _entry_name(self):
    return self.verifier.rpartition("@")[0]


def _entry_passed(self):
    return self.ok and self.exit == 0


Entry.name = property(_entry_name)
Entry.passed = property(_entry_passed)

EDIT_TEXT = "verifier-cost edit"
HASH_COMMENT = {".toml", ".yml", ".yaml", ".py", ".sh", ".cfg", ".ini", ".txt"}
SLASH_COMMENT = {".rs", ".c", ".h", ".cc", ".cpp", ".go", ".js", ".ts", ".java"}
PLAIN = {".md"}
NO_EDIT_NAMES = {"Cargo.lock"}


def glob_regex(glob):
    """The regex of an ank input glob: `*` crosses separators as ank's do (they
    compile without literal_separator), `**/` matches zero directories or more,
    braces take an empty alternative."""
    g = glob.replace("\\", "/")
    out = []
    i = 0
    while i < len(g):
        c = g[i]
        if g.startswith("**/", i) and (i == 0 or g[i - 1] == "/"):
            out.append("(?:.*/)?")
            i += 3
        elif g.startswith("**", i):
            out.append(".*")
            i += 2
        elif c == "*":
            out.append(".*")
            i += 1
        elif c == "?":
            out.append(".")
            i += 1
        elif c == "[":
            j = g.find("]", i + 2)
            if j == -1:
                out.append(re.escape(c))
                i += 1
            else:
                body = g[i + 1 : j]
                if body[:1] in ("!", "^"):
                    body = "^" + body[1:]
                out.append("[" + body.replace("\\", "\\\\") + "]")
                i = j + 1
        elif c == "{":
            j = g.find("}", i)
            if j == -1:
                out.append(re.escape(c))
                i += 1
            else:
                alts = g[i + 1 : j].split(",")
                out.append("(?:" + "|".join(re.escape(a) for a in alts) + ")")
                i = j + 1
        else:
            out.append(re.escape(c))
            i += 1
    return "".join(out)


_GLOBS = {}


def glob_match(glob, path):
    rx = _GLOBS.get(glob)
    if rx is None:
        rx = _GLOBS[glob] = re.compile(glob_regex(glob) + r"\Z", re.S)
    return rx.match(path.rstrip("/")) is not None


def whole_tree(inputs):
    """A verifier declaring no inputs, or "**" among them, reads every file."""
    return inputs is None or "**" in inputs


def edit_line(path):
    """The line appended to `path`, in a form its type reads as harmless, or
    None for a file the script will not edit."""
    base = os.path.basename(path)
    if base in NO_EDIT_NAMES:
        return None
    ext = os.path.splitext(base)[1]
    if ext in HASH_COMMENT:
        return f"# {EDIT_TEXT}\n"
    if ext in SLASH_COMMENT:
        return f"// {EDIT_TEXT}\n"
    if ext in PLAIN:
        return f"{EDIT_TEXT}\n"
    return None


def pick_edit(files, verifiers):
    """A tracked file whose path the inputs of exactly one declared verifier
    match, verifiers reading the whole tree aside, and that the script can edit:
    one matched by a default verifier first, then by path. Returns (path,
    verifier) or None."""
    scoped = [v for v in verifiers.values() if not whole_tree(v.inputs)]
    found = []
    for p in files:
        if edit_line(p) is None:
            continue
        hits = [v for v in scoped if any(glob_match(g, p) for g in v.inputs)]
        if len(hits) == 1:
            found.append((not hits[0].default, p, hits[0].name))
    if not found:
        return None
    found.sort()
    return found[0][1], found[0][2]


def parse_entry(text):
    fields = {}
    for line in text.splitlines():
        k, sep, v = line.partition(": ")
        if sep:
            fields[k] = v
    try:
        code = fields["exit"]
        return Entry(
            fields["verifier"],
            fields["inputs"],
            fields["ok"] == "true",
            None if code == "none" else int(code),
            int(fields["at"]),
        )
    except (KeyError, ValueError):
        return None


def read_registry(path):
    """Every entry of the registry directory, by file name; files starting
    with '.' are a writer's temporaries."""
    out = {}
    try:
        names = sorted(os.listdir(path))
    except OSError:
        return out
    for n in names:
        if n.startswith("."):
            continue
        try:
            with open(os.path.join(path, n), encoding="utf-8") as f:
                e = parse_entry(f.read())
        except OSError:
            continue
        if e is not None:
            out[n] = e
    return out


def forge_registry(path, at):
    """Rewrites the `at:` of every entry to `at`. Returns how many."""
    n = 0
    for name in read_registry(path):
        p = os.path.join(path, name)
        with open(p, encoding="utf-8") as f:
            lines = f.read().splitlines()
        lines = [f"at: {at}" if line.startswith("at: ") else line for line in lines]
        with open(p, "w", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
        n += 1
    return n


def derive_reason(name, inputs, before, after, mode, now, max_age):
    """Why a verifier that ran was not reused, from the registry before and
    after the step. `mode` is "verify", "fresh" or "done"."""
    wrote = [f for f, e in after.items() if e.name == name and before.get(f) != e]
    if not wrote:
        return "unrecorded"
    key = wrote[0]
    if key in before:
        b = before[key]
        if not b.passed:
            return "last-failed"
        if now - b.at > max_age:
            return "expired"
        if mode == "fresh":
            return "fresh"
        if mode == "verify":
            return "verify-never-reuses"
        return "unexplained"
    mine = [e for e in before.values() if e.name == name]
    if not mine:
        return "no-entry"
    if any(e.verifier == after[key].verifier for e in mine):
        return "key-changed-whole-tree" if whole_tree(inputs) else "key-changed-inputs"
    return "key-changed-definition"


ANSI = re.compile(r"\x1b\[[0-9;]*m")
RUNNING = re.compile(r"^running: (\S+) \.\.\. (ok|FAILED|reused)(?: \(([0-9.]+)s\))?")
SKIPPED = re.compile(r"^\s+(\S+)\s+skipped, no input changed")


def parse_ank_output(text):
    """name -> (status, verdict, seconds) from what verify and done print."""
    out = {}
    for line in ANSI.sub("", text).splitlines():
        m = RUNNING.match(line)
        if m:
            name, word, secs = m.groups()
            if word == "reused":
                out[name] = ("reused", "", None)
            else:
                out[name] = ("ran", word, float(secs) if secs else None)
            continue
        m = SKIPPED.match(line)
        if m:
            out[m.group(1)] = ("skipped", "", None)
    return out


def count_rustc(path):
    counts = collections.Counter()
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                counts[line.rstrip("\n")] += 1
    except OSError:
        pass
    return dict(counts)


def count_git_trace(path):
    n = 0
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                if "trace: built-in: git" in line:
                    n += 1
    except OSError:
        pass
    return n


def count_trace2(path):
    """ANK_VERIFIER value -> git processes, "" for those no verifier started."""
    starts = set()
    owner = {}
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                if '"event":"start"' in line:
                    starts.add(json.loads(line)["sid"])
                elif '"param":"ANK_VERIFIER"' in line:
                    ev = json.loads(line)
                    owner[ev["sid"]] = ev.get("value", "")
    except OSError:
        pass
    return dict(collections.Counter(owner.get(s, "") for s in starts))


def parse_duration(text):
    t = text.strip()
    units = {"s": 1, "m": 60, "h": 3600, "d": 86400}
    return int(t[:-1]) * units[t[-1]]


def share(part, whole):
    return f"{100 * part / whole:.0f}%" if whole > 0 else "-"


def refuse_workdir(path):
    real = os.path.realpath(path)
    if real == "/tmp" or real.startswith("/tmp/"):
        return f"{path} is under /tmp: name a work directory on disk"
    return None


def compare(base, other, steps, only=None):
    """Runs of `base` in `steps`, of the verifiers in `only` when given, that
    `other` did not run: (step, verifier, what other did, seconds base
    printed), and their seconds summed."""
    theirs = {(r.step, r.verifier): r for r in other}
    gone = []
    for r in base:
        if r.step not in steps or r.status != "ran":
            continue
        if only is not None and r.verifier not in only:
            continue
        o = theirs.get((r.step, r.verifier))
        if o is not None and o.status in ("reused", "skipped"):
            gone.append((r.step, r.verifier, o.status, r.seconds))
    return {
        "became_not_run": gone,
        "seconds_removed": round(sum(s or 0.0 for *_, s in gone), 1),
    }


# ---------------------------------------------------------------------------
# The run
# ---------------------------------------------------------------------------

# Python and not sh: cargo hands rustc CARGO_BIN_EXE_<bin>, a bin name may
# carry a '-', and dash drops a variable whose name is not an identifier when it
# execs, so an sh wrapper broke the very builds it counted.
WRAPPER = """#!{python}
import os, sys
fd = os.open(os.environ["VC_RUSTC_LOG"], os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
os.write(fd, (os.environ.get("ANK_VERIFIER", "") + "\\n").encode())
os.close(fd)
inner = os.environ.get("VC_INNER_WRAPPER", "")
argv = ([inner] if inner else []) + sys.argv[1:]
os.execvp(argv[0], argv)
"""


def write_wrapper(bindir):
    """Writes the counting RUSTC_WRAPPER into `bindir` and returns its path."""
    os.makedirs(bindir, exist_ok=True)
    path = os.path.join(bindir, "rustc-count")
    with open(path, "w") as f:
        f.write(WRAPPER.format(python=sys.executable))
    os.chmod(path, 0o755)
    return path


class Keeper(threading.Thread):
    """Hard-links every ank-verify-*.out that appears in `tmp` into `dest`
    while a step runs: ank removes a verifier's output when it ends, and ank
    verify keeps none of a failure."""

    def __init__(self, tmp, dest):
        super().__init__(daemon=True)
        self.tmp, self.dest, self.stop = tmp, dest, threading.Event()

    def run(self):
        while not self.stop.is_set():
            self.sweep()
            self.stop.wait(0.2)
        self.sweep()

    def sweep(self):
        try:
            names = os.listdir(self.tmp)
        except OSError:
            return
        for n in names:
            if n.startswith("ank-verify-") and n.endswith(".out"):
                target = os.path.join(self.dest, n)
                if not os.path.exists(target):
                    os.makedirs(self.dest, exist_ok=True)
                    try:
                        os.link(os.path.join(self.tmp, n), target)
                    except OSError:
                        pass

TSV_HEADER = "step\tverifier\tstatus\treason\tseconds\trustc\tgit"


def say(text=""):
    print(text, flush=True)


class Bench:
    def __init__(self, args):
        self.args = args
        self.wd = os.path.abspath(args.workdir)
        self.clone = os.path.join(self.wd, "clone")
        self.wt = {"A": os.path.join(self.wd, "wt-a"), "B": os.path.join(self.wd, "wt-b")}
        self.rows = []
        self.env = dict(os.environ)
        self.env.pop("CARGO_TARGET_DIR", None)
        self.env["TMPDIR"] = os.path.join(self.wd, "tmp")
        self.env["ANK_AGENT"] = "verifier-cost"
        trusted = self.env.get("MISE_TRUSTED_CONFIG_PATHS")
        self.env["MISE_TRUSTED_CONFIG_PATHS"] = self.wd + (":" + trusted if trusted else "")
        self.inner_wrapper = self.env.pop("RUSTC_WRAPPER", "")
        self.wall = {}
        self.exit = {}

    # -- processes ---------------------------------------------------------

    def git(self, *argv, cwd=None, check=True):
        r = subprocess.run(
            ["git", *argv],
            cwd=cwd or self.clone,
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        if check and r.returncode != 0:
            sys.exit(f"git {' '.join(argv)} failed ({r.returncode}): {r.stderr.strip()}")
        return r.stdout

    def ank(self, *argv, cwd=None, check=True):
        r = subprocess.run(
            [self.args.ank, *argv],
            cwd=cwd or self.clone,
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        if check and r.returncode != 0:
            sys.exit(f"ank {' '.join(argv)} failed ({r.returncode}): {r.stdout.strip()}")
        return r.stdout

    # -- setup -------------------------------------------------------------

    def setup(self):
        src = os.path.abspath(self.args.repo)
        self.commit = subprocess.run(
            ["git", "-C", src, "rev-parse", "--verify", (self.args.commit or "HEAD") + "^{commit}"],
            stdout=subprocess.PIPE,
            text=True,
            check=True,
        ).stdout.strip()
        os.makedirs(self.env["TMPDIR"], exist_ok=True)
        self.wrapper = write_wrapper(os.path.join(self.wd, "bin"))

        subprocess.run(["git", "clone", "-q", src, self.clone], env=self.env, check=True)
        self.git("fetch", "-q", "origin", "+refs/ank/*:refs/ank/*")
        self.git("config", "commit.gpgsign", "false")
        self.git("config", "tag.gpgsign", "false")
        self.git("config", "user.name", "verifier-cost")
        self.git("config", "user.email", "verifier-cost@invalid")
        self.git("checkout", "-q", "--detach", self.commit)
        self.read_config()
        self.git("checkout", "-q", "-B", self.default_branch, self.commit)
        # Nothing ank does in the clone may reach the repository measured.
        self.git("remote", "set-url", "origin", os.path.join(self.wd, "absent.git"))

        for spec in self.args.set_inputs:
            name, _, globs = spec.partition("=")
            value = json.dumps([g for g in globs.split(",") if g])
            self.ank("config", f"verifiers.{name}.inputs", value)
            self.git("add", os.path.join(".ank", "config.yml"))
            self.git("commit", "-q", "-m", f"verifier-cost: inputs of {name}")
        self.read_config()

        out = self.ank(
            "new", "task", "--json",
            "--title", "verifier-cost throwaway task",
            "--scope", "**",
            "--criteria", "the declared verifiers pass",
        )
        self.task = json.loads(out.splitlines()[-1])["id"]
        self.git("add", ".ank")
        self.git("commit", "-q", "-m", f"verifier-cost: {self.task}")
        shown = self.ank("show", self.task)
        m = re.search(r"^verify: \[(.*)\]$", shown, re.M)
        self.task_verify = [v.strip() for v in m.group(1).split(",")] if m else []

        self.refs0 = self.refs()
        self.registry = os.path.join(
            os.path.realpath(os.path.join(self.clone, self.git("rev-parse", "--git-common-dir").strip())),
            "ank",
            "runs",
        )
        self.add_worktree("A")

        files = self.git("ls-files", cwd=self.wt["A"]).splitlines()
        if self.args.edit:
            hits = [
                v.name for v in self.verifiers.values()
                if not whole_tree(v.inputs) and any(glob_match(g, self.args.edit) for g in v.inputs)
            ]
            if edit_line(self.args.edit) is None or self.args.edit not in files:
                sys.exit(f"--edit {self.args.edit}: not a tracked file of a type the script edits")
            self.edit = (self.args.edit, ",".join(hits) or "(none)")
        else:
            self.edit = pick_edit(files, self.verifiers)
            if self.edit is None:
                sys.exit("no tracked file is matched by the inputs of exactly one verifier")

    def read_config(self):
        doc = json.loads(self.ank("config", "--list", "--json"))
        values = {e["key"]: e for e in doc["entries"]}
        self.verifiers = collections.OrderedDict()
        for key, e in values.items():
            if not key.startswith("verifiers.") or not key.endswith(".run"):
                continue
            name = key[len("verifiers.") : -len(".run")]
            self.verifiers[name] = Verifier(
                name,
                values[f"verifiers.{name}.inputs"]["typed"],
                bool(values[f"verifiers.{name}.default"]["typed"]),
            )
        self.default_branch = values["default_branch"]["value"] or "main"
        self.max_age_text = values["proof.reuse_max_age"]["value"]
        self.max_age = parse_duration(self.max_age_text)
        self.verifier_jobs = values["verifier_jobs"]["value"]
        self.verifier_lock = values["verifier_lock"]["value"]

    def refs(self):
        out = self.git("for-each-ref", "refs/ank", "--format=%(refname) %(objectname)")
        return dict(line.split(" ", 1) for line in out.splitlines())

    def add_worktree(self, which):
        branch = "verifier-cost-" + which.lower()
        self.git("worktree", "add", "-q", "-b", branch, self.wt[which], self.default_branch)

    def reclaim(self, which):
        """The task file and refs/ank/* back to what they were before the
        first claim, then a claim from worktree `which`."""
        wt = self.wt[which]
        self.git("checkout", "-q", "HEAD", "--", ".ank", cwd=wt)
        self.git("clean", "-fdq", "--", ".ank", cwd=wt)
        now = self.refs()
        lines = [f"delete {r}" for r in now if r not in self.refs0]
        lines += [f"update {r} {s}" for r, s in self.refs0.items() if now.get(r) != s]
        if lines:
            subprocess.run(
                ["git", "update-ref", "--stdin"],
                cwd=self.clone,
                env=self.env,
                input="\n".join(lines) + "\n",
                text=True,
                check=True,
            )
        self.ank("claim", self.task, "-q", cwd=wt)

    def apply_edit(self, which):
        path = os.path.join(self.wt[which], self.edit[0])
        with open(path, "a", encoding="utf-8") as f:
            f.write(edit_line(self.edit[0]))

    def revert_edit(self, which):
        self.git("checkout", "-q", "HEAD", "--", self.edit[0], cwd=self.wt[which])

    # -- one step ----------------------------------------------------------

    def step(self, n, which, argv, mode):
        label = f"{n}"
        traces = os.path.join(self.wd, "traces")
        os.makedirs(traces, exist_ok=True)
        rustc_log = os.path.join(traces, f"{self.args.label}-{n}.rustc")
        trace = os.path.join(traces, f"{self.args.label}-{n}.git")
        trace2 = os.path.join(traces, f"{self.args.label}-{n}.git2")
        for p in (rustc_log, trace, trace2):
            if os.path.exists(p):
                os.remove(p)
        env = dict(self.env)
        env.update(
            RUSTC_WRAPPER=self.wrapper,
            VC_RUSTC_LOG=rustc_log,
            VC_INNER_WRAPPER=self.inner_wrapper,
            GIT_TRACE=trace,
            GIT_TRACE2_EVENT=trace2,
            GIT_TRACE2_ENV_VARS="ANK_VERIFIER",
        )
        before = read_registry(self.registry)
        now = int(time.time())
        kept = os.path.join(self.wd, "kept", f"{self.args.label}-{n}")
        keeper = Keeper(self.env["TMPDIR"], kept)
        keeper.start()
        t0 = time.monotonic()
        r = subprocess.run(
            [self.args.ank, *argv],
            cwd=self.wt[which],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        wall = time.monotonic() - t0
        keeper.stop.set()
        keeper.join()
        # What done keeps of a failure, whole, before the next pass removes it.
        output = os.path.join(os.path.dirname(self.registry), "output")
        if os.path.isdir(output):
            shutil.copytree(output, os.path.join(kept, "output"), dirs_exist_ok=True)
        after = read_registry(self.registry)
        with open(os.path.join(self.wd, f"{self.args.label}-{n}.out"), "w") as f:
            f.write(r.stdout)

        printed = parse_ank_output(r.stdout)
        rustc = count_rustc(rustc_log)
        git2 = count_trace2(trace2)
        git_total = count_git_trace(trace)
        for p in (rustc_log, trace, trace2):
            if os.path.exists(p):
                os.remove(p)

        verb = argv[0]
        say(f"step {label}: ank {' '.join(argv)} in worktree {which}, exit {r.returncode}")
        for name, v in self.verifiers.items():
            wrote = any(e.name == name and before.get(f) != e for f, e in after.items())
            if name in printed:
                status, verdict, secs = printed[name]
            elif wrote:
                status, verdict, secs = "ran", "unprinted", None
            elif verb == "done" and name not in self.task_verify:
                status, verdict, secs = "not-declared", "", None
            elif rustc.get(name) or git2.get(name):
                # Started, then stopped when another verifier failed: no
                # answer, no entry, and nothing printed.
                status, verdict, secs = "killed", "", None
            elif r.returncode != 0:
                # ank stopped reporting at the first failure.
                status, verdict, secs = "unreported", "", None
            else:
                status, verdict, secs = "not-run", "", None
            reason = ""
            if status == "ran":
                reason = derive_reason(name, v.inputs, before, after, mode, now, self.max_age)
                if verdict == "FAILED":
                    reason += " (failed)"
            self.add(Row(label, name, status, reason, secs, rustc.get(name, 0), git2.get(name, 0)))
        self.add(Row(label, "(ank itself)", "", "", None, rustc.get("", 0), git2.get("", 0)))
        self.add(Row(label, "(step)", "", "", round(wall, 1), sum(rustc.values()), git_total))
        self.wall[label] = wall
        self.exit[label] = r.returncode
        say()

    def add(self, row):
        self.rows.append(row)
        secs = "-" if row.seconds is None else f"{row.seconds:.1f}s"
        say(
            f"  {row.step:>2}  {row.verifier:<24} {row.status:<13} {row.reason:<30} "
            f"{secs:>9}  rustc {row.rustc:>5}  git {row.git:>6}"
        )

    # -- the scenario --------------------------------------------------------

    def run(self):
        steps = {s.strip() for s in self.args.steps.split(",") if s.strip()}
        self.setup()
        self.header()
        if "1" in steps:
            self.step(1, "A", ["verify"], "verify")
        if "2" in steps:
            self.step(2, "A", ["verify"], "verify")
        if "3" in steps:
            self.apply_edit("A")
            self.step(3, "A", ["verify"], "verify")
            self.revert_edit("A")
        if "4" in steps:
            self.reclaim("A")
            self.step(4, "A", ["done", self.task], "done")
        if "5" in steps:
            self.reclaim("A")
            n = forge_registry(self.registry, int(time.time()) - self.max_age - 60)
            say(f"(registry: {n} entries forged {self.max_age_text} + 60s into the past)")
            self.step(5, "A", ["done", self.task], "done")
        if "6" in steps:
            self.reclaim("A")
            self.step(6, "A", ["done", self.task, "--fresh"], "fresh")
        if "7" in steps or "8" in steps:
            self.add_worktree("B")
        if "7" in steps:
            self.reclaim("B")
            self.step(7, "B", ["done", self.task], "done")
        if "8" in steps:
            self.apply_edit("B")
            self.reclaim("B")
            self.step(8, "B", ["done", self.task], "done")
        self.summary()
        self.write_tsv()
        if self.args.compare:
            self.print_compare()

    def header(self):
        decl = list(self.verifiers.values())
        with_inputs = [v for v in decl if v.inputs is not None]
        star = [v for v in with_inputs if "**" in v.inputs]
        say(f"repository: {os.path.abspath(self.args.repo)} at {self.commit}")
        say(f"ank: {self.ank('--version').strip()}")
        jobs = self.verifier_jobs if self.verifier_jobs is not None else f"unset, so {os.cpu_count()}"
        say(
            f"machine: {os.cpu_count()} cores; verifier_jobs {jobs}; "
            f"verifier_lock {self.verifier_lock}; proof.reuse_max_age {self.max_age_text}"
        )
        say(
            f"verifiers: {len(decl)} declared, {len(with_inputs)} declare inputs, "
            f"{len(star)} of those declare \"**\"; default: "
            + ", ".join(v.name for v in decl if v.default)
        )
        for spec in self.args.set_inputs:
            say(f"inputs replaced in the clone: {spec}")
        say(f"throwaway task {self.task} declares: {', '.join(self.task_verify) or '(none)'}")
        say(f"one-line edit: {self.edit[0]}, matched by {self.edit[1]} among the verifiers not reading the whole tree")
        say()

    def summary(self):
        say("summary")
        two = [r for r in self.rows if r.step == "2" and r.status == "ran"]
        for r in two:
            say(f"  step 2 reran {r.verifier}: printed {r.seconds}s, {r.rustc} rustc, reason {r.reason}")
        if "2" in self.wall and not two:
            say("  step 2 ran no verifier")
        four = [r for r in self.rows if r.step == "4" and r.status == "ran" and r.seconds is not None]
        if four:
            top = max(four, key=lambda r: r.seconds)
            wall = self.wall["4"]
            total = sum(r.seconds for r in four)
            say(
                f"  step 4 costliest: {top.verifier} {top.seconds:.1f}s, {share(top.seconds, wall)} "
                f"of the step's {wall:.1f}s wall, {share(top.seconds, total)} of the "
                f"{total:.1f}s its verifiers printed together"
            )
        for step in sorted(self.wall):
            ran = sum(1 for r in self.rows if r.step == step and r.status == "ran")
            reused = sum(1 for r in self.rows if r.step == step and r.status == "reused")
            say(f"  step {step}: exit {self.exit[step]}, {ran} ran, {reused} reused, wall {self.wall[step]:.1f}s")
        say()

    def write_tsv(self):
        path = os.path.join(self.wd, f"{self.args.label}.tsv")
        with open(path, "w", encoding="utf-8") as f:
            f.write(TSV_HEADER + "\n")
            for r in self.rows:
                secs = "" if r.seconds is None else f"{r.seconds}"
                f.write("\t".join([r.step, r.verifier, r.status, r.reason, secs, str(r.rustc), str(r.git)]) + "\n")
        say(f"table: {path}")

    def print_compare(self):
        base = read_tsv(self.args.compare)
        only = {spec.partition("=")[0] for spec in self.args.set_inputs} or None
        got = compare(base, self.rows, steps={"3", "8"}, only=only)
        which = ", ".join(sorted(only)) if only else "every verifier"
        say(f"compared with {self.args.compare}, steps 3 and 8, {which}:")
        for step, name, status, secs in got["became_not_run"]:
            say(f"  step {step} {name}: ran there ({secs}s printed), {status} here")
        say(f"  {len(got['became_not_run'])} run(s) no longer made, {got['seconds_removed']}s of printed verifier time")

    def cleanup(self):
        if self.args.keep:
            return
        for p in [*self.wt.values(), self.clone, self.env["TMPDIR"], os.path.join(self.wd, "traces")]:
            shutil.rmtree(p, ignore_errors=True)


def read_tsv(path):
    rows = []
    with open(path, encoding="utf-8") as f:
        next(f)
        for line in f:
            step, verifier, status, reason, secs, rustc, git = line.rstrip("\n").split("\t")
            rows.append(Row(step, verifier, status, reason, float(secs) if secs else None, int(rustc), int(git)))
    return rows


def this_repository():
    here = os.path.dirname(os.path.abspath(__file__))
    return subprocess.run(
        ["git", "-C", here, "rev-parse", "--show-toplevel"],
        stdout=subprocess.PIPE,
        text=True,
        check=True,
    ).stdout.strip()


def main(argv=None):
    p = argparse.ArgumentParser(description="What ank done costs per verifier, cold and warm.")
    p.add_argument("repo", nargs="?", help="the repository to measure, this one when omitted")
    p.add_argument("--workdir", required=True, help="a work directory the caller names, never /tmp")
    p.add_argument("--commit")
    p.add_argument("--ank", default="ank")
    p.add_argument("--steps", default="1,2,3,4,5,6,7,8")
    p.add_argument("--edit")
    p.add_argument("--set-inputs", action="append", default=[], metavar="NAME=GLOB,GLOB")
    p.add_argument("--label", default="run")
    p.add_argument("--compare")
    p.add_argument("--keep", action="store_true")
    args = p.parse_args(argv)
    args.repo = args.repo or this_repository()
    refused = refuse_workdir(args.workdir)
    if refused:
        sys.exit(refused)
    wd = os.path.abspath(args.workdir)
    if os.path.exists(os.path.join(wd, "clone")):
        sys.exit(f"{wd}/clone exists: name an empty work directory, or remove it")
    os.makedirs(wd, exist_ok=True)
    bench = Bench(args)
    try:
        bench.run()
    finally:
        bench.cleanup()


if __name__ == "__main__":
    main()
