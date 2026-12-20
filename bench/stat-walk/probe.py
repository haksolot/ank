#!/usr/bin/env python3
"""Whether a warm verb could skip stat-ing every hot file (TASK-9711fbfd3a0c).

    python3 bench/stat-walk/probe.py <work-dir> [--ank PATH]
    python3 bench/stat-walk/probe.py <work-dir> --corpus-repo <repo> [--rev REV]

A warm refresh stats every entity file and lets the stat vouch for it
(ADR-1556aaffe0c5). Three things could vouch for a whole unchanged tree
instead: the directory's own metadata, a resident watcher, a packed listing.
Each is only as good as the writes it notices, so this writes one entity file
in each way an entity file is written in practice -- ank's own verbs, git
checkout and merge, an editor saving in place or writing and renaming, a touch
with an older mtime, a write in the same second as the last refresh -- in a
throwaway repository under <work-dir>, and reports for each:

  content   whether the bytes ank indexes changed (a touch does not)
  dir m/s/i whether `.ank/entities`'s mtime, size and inode moved
  file ino  whether the written file's inode moved (a rename gives a new one)
  notify    events the platform's notifier reported on `.ank/entities`, armed
            before the write: inotify on Linux, a kqueue on the directory's
            vnode on macOS, ReadDirectoryChangesW on Windows (`-` elsewhere)
  hashed    files the next refresh hashed, from ANK_INDEX_REFRESHED
  indexed   rows it rewrote
  ank sees  whether the next verb answers from the new bytes: `find` on the
            marker the write put in, or no longer listing a deleted file

and which of the three would MISS the change: the directory, the notifier, and
ank's current refresh for reference.

With --corpus-repo, it also clones that repository the way
bench/index-cost/measure.py does (the archive moved hot by quarters) and counts
the files `status` and `show <id>` stat on a warm index, which is what a
vouching candidate would save there.

Standard library only, outside the cargo workspace, and never run in CI: it
measures one machine and one filesystem, and its tables are kept in the task's
log.
"""

import argparse
import ctypes
import os
import re
import shutil
import struct
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "index-cost"))

import measure  # noqa: E402  (bench/index-cost: parse_refreshed, base_env, build_corpus)

ID_RE = re.compile(r"TASK-[0-9a-f]{12}")
PLACEHOLDER = "aaaaaaaa"


# ---------------------------------------------------------------- pure parts


def dir_changes(before, after):
    """Per field, whether it moved; None where either side could not state it."""
    out = {}
    for k in ("mtime", "size", "inode"):
        a, b = before.get(k), after.get(k)
        out[k] = None if a is None or b is None else a != b
    return out


def parse_inotify(buf):
    """(mask, name) for each struct inotify_event in a read of the fd."""
    out = []
    i = 0
    while i + 16 <= len(buf):
        _wd, mask, _cookie, n = struct.unpack_from("iIII", buf, i)
        name = buf[i + 16 : i + 16 + n].split(b"\0", 1)[0].decode("utf-8", "replace")
        out.append((mask, name))
        i += 16 + n
    return out


def misses(row):
    """For a written case, whether each mechanism would have let a stale row
    stand. A field it cannot state is not a move, so it cannot vouch for one."""
    if not row["changed"]:
        return {"dir": False, "notify": False, "refresh": False}
    dir_moved = any(v is True for v in row["dir"].values())
    notify = row["notify"]
    return {
        "dir": not dir_moved,
        "notify": None if notify is None else notify == 0,
        "refresh": not row["ank_sees"],
    }


def _cell(v, yes="moved", no="same"):
    if v is None:
        return "-"
    if isinstance(v, bool):
        return yes if v else no
    return str(v)


COLUMNS = (
    "case", "content", "dir mtime", "dir size", "dir inode", "file ino",
    "notify", "hashed", "indexed", "ank sees", "miss:dir", "miss:notify", "miss:refresh",
)


def table(rows):
    lines = [list(COLUMNS)]
    for r in rows:
        m = misses(r)

        def miss(v):
            if not r["changed"]:
                return "n/a"
            return _cell(v, yes="MISS", no="ok")

        lines.append(
            [
                r["case"],
                _cell(r["changed"], "changed", "same"),
                _cell(r["dir"]["mtime"]),
                _cell(r["dir"]["size"]),
                _cell(r["dir"]["inode"]),
                _cell(r.get("file_inode")),
                _cell(r["notify"]),
                _cell(r.get("hashed")),
                _cell(r.get("indexed")),
                _cell(r["ank_sees"], "yes", "no"),
                miss(m["dir"]),
                miss(m["notify"]),
                miss(m["refresh"]),
            ]
        )
    w = [max(len(l[i]) for l in lines) for i in range(len(COLUMNS))]
    return "\n".join(
        "  ".join(c.ljust(w[i]) if i == 0 else c.rjust(w[i]) for i, c in enumerate(l)).rstrip()
        for l in lines
    )


# ---------------------------------------------------------------- notifiers


class Inotify:
    """inotify on the directory, through libc: Linux."""

    name = "inotify on the directory"
    MASK = 0x2 | 0x4 | 0x8 | 0x40 | 0x80 | 0x100 | 0x200  # MODIFY ATTRIB CLOSE_WRITE MOVED_* CREATE DELETE

    def __init__(self):
        self.libc = ctypes.CDLL(None, use_errno=True)

    def arm(self, d):
        self.fd = self.libc.inotify_init1(0o4000)  # IN_NONBLOCK
        if self.fd < 0 or self.libc.inotify_add_watch(self.fd, d.encode(), self.MASK) < 0:
            raise OSError(ctypes.get_errno(), "inotify")

    def collect(self):
        time.sleep(0.2)
        buf = b""
        while True:
            try:
                chunk = os.read(self.fd, 65536)
            except BlockingIOError:
                break
            if not chunk:
                break
            buf += chunk
        os.close(self.fd)
        return parse_inotify(buf)


class Kqueue:
    """A kqueue on the directory's vnode: macOS. FSEvents, which reports
    files, is not reachable from the standard library and is not measured."""

    name = "kqueue on the directory's vnode"

    def arm(self, d):
        import select

        self.fd = os.open(d, 0x8000)  # O_EVTONLY
        self.kq = select.kqueue()
        ff = select.KQ_NOTE_WRITE | select.KQ_NOTE_EXTEND | select.KQ_NOTE_ATTRIB
        ff |= select.KQ_NOTE_LINK | select.KQ_NOTE_RENAME | select.KQ_NOTE_DELETE
        ev = select.kevent(
            self.fd,
            filter=select.KQ_FILTER_VNODE,
            flags=select.KQ_EV_ADD | select.KQ_EV_CLEAR,
            fflags=ff,
        )
        self.kq.control([ev], 0, 0)

    def collect(self):
        evs = self.kq.control(None, 16, 0.3)
        self.kq.close()
        os.close(self.fd)
        return [(e.fflags, "") for e in evs]


class DirectoryChanges:
    """ReadDirectoryChangesW on the directory: Windows."""

    name = "ReadDirectoryChangesW on the directory"
    # FILE_NAME DIR_NAME ATTRIBUTES SIZE LAST_WRITE CREATION
    FILTER = 0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x40

    def __init__(self):
        from ctypes import wintypes

        k = ctypes.WinDLL("kernel32", use_last_error=True)
        k.CreateFileW.restype = wintypes.HANDLE
        k.CreateFileW.argtypes = [
            wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p,
            wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE,
        ]
        k.ReadDirectoryChangesW.argtypes = [
            wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD, wintypes.BOOL, wintypes.DWORD,
            ctypes.POINTER(wintypes.DWORD), ctypes.c_void_p, ctypes.c_void_p,
        ]
        k.CancelIoEx.argtypes = [wintypes.HANDLE, ctypes.c_void_p]
        k.CloseHandle.argtypes = [wintypes.HANDLE]
        self.k = k
        self.wintypes = wintypes

    def arm(self, d):
        h = self.k.CreateFileW(d, 0x1, 0x7, None, 3, 0x02000000, None)
        if h is None or h == ctypes.c_void_p(-1).value:
            raise OSError(ctypes.get_last_error(), "CreateFileW")
        self.h = h
        self.buf = ctypes.create_string_buffer(65536)
        self.got = self.wintypes.DWORD(0)
        self.ok = None

        def wait():
            self.ok = self.k.ReadDirectoryChangesW(
                self.h, self.buf, len(self.buf), False, self.FILTER, ctypes.byref(self.got), None, None
            )

        self.t = threading.Thread(target=wait, daemon=True)
        self.t.start()
        time.sleep(0.2)  # the call has to be pending before the write

    def collect(self):
        self.t.join(1.0)
        if self.t.is_alive():
            self.k.CancelIoEx(self.h, None)
            self.t.join(1.0)
        self.k.CloseHandle(self.h)
        if not self.ok:
            return []
        out, i, raw = [], 0, self.buf.raw[: self.got.value]
        while i + 12 <= len(raw):
            nxt, action, n = struct.unpack_from("III", raw, i)
            name = raw[i + 12 : i + 12 + n].decode("utf-16-le", "replace")
            out.append((action, name))
            if not nxt:
                break
            i += nxt
        return out


def notifier():
    try:
        if sys.platform.startswith("linux"):
            return Inotify()
        if sys.platform == "darwin":
            return Kqueue()
        if sys.platform == "win32":
            return DirectoryChanges()
    except (OSError, AttributeError):
        pass
    return None


# ---------------------------------------------------------------- the repo


def stat_of(path):
    try:
        st = os.stat(path)
    except FileNotFoundError:
        return {"mtime": None, "size": None, "inode": None}
    return {"mtime": st.st_mtime_ns, "size": st.st_size, "inode": st.st_ino or None}


def filesystem(path):
    """The filesystem type under path, where the platform says it cheaply."""
    path = os.path.abspath(path)
    try:
        if sys.platform.startswith("linux"):
            best = ("", "?")
            with open("/proc/mounts") as f:
                for line in f:
                    _dev, mnt, typ = line.split()[:3]
                    if (path + "/").startswith(mnt.rstrip("/") + "/") and len(mnt) >= len(best[0]):
                        best = (mnt, typ)
            return best[1]
        if sys.platform == "darwin":
            out = subprocess.run(["df", path], capture_output=True, text=True).stdout.splitlines()[-1]
            dev = out.split()[0]
            for line in subprocess.run(["mount"], capture_output=True, text=True).stdout.splitlines():
                if line.startswith(dev + " "):
                    return line.split("(", 1)[1].split(",", 1)[0]
    except (OSError, IndexError):
        pass
    return "?"


class Repo:
    def __init__(self, root, ank, traces):
        self.root = root
        self.ank_bin = ank
        self.traces = traces
        self.entities = os.path.join(root, ".ank", "entities")
        os.makedirs(traces, exist_ok=True)

    def env(self):
        env = measure.base_env()
        env["ANK_AGENT"] = "bench/stat-walk"
        env["ANK_WATCH_DECLARE"] = "off"
        return env

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True, env=self.env(),
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def ank(self, *args, check=True):
        """Run ank; return (exit, stdout, refreshed counts)."""
        path = os.path.join(self.traces, "refreshed")
        if os.path.exists(path):
            os.remove(path)
        env = self.env()
        env["ANK_INDEX_REFRESHED"] = path
        p = subprocess.run([self.ank_bin, *args], cwd=self.root, env=env, capture_output=True, text=True)
        if check and p.returncode not in (0, 8):
            raise RuntimeError(f"ank {' '.join(args)}: exit {p.returncode}\n{p.stdout}{p.stderr}")
        try:
            with open(path) as f:
                r = measure.parse_refreshed(f.read())
        except FileNotFoundError:
            r = measure.parse_refreshed("")
        return p.returncode, p.stdout, r

    def path_of(self, tid):
        return os.path.join(self.entities, tid + ".md")

    def last_write(self):
        """meta.last_write of the index, in ns, for the same-second case."""
        import sqlite3

        d = os.path.join(self.root, ".ank")
        for n in sorted(os.listdir(d)):
            if not n.startswith("index.db") or n.endswith(("-wal", "-shm", "-journal")):
                continue
            try:
                uri = "file:" + os.path.join(d, n).replace("\\", "/") + "?mode=ro"
                c = sqlite3.connect(uri, uri=True)
                v = c.execute("SELECT value FROM meta WHERE key = 'last_write'").fetchone()
                c.close()
                if v:
                    return int(v[0])
            except sqlite3.Error:
                continue
        return None


def marker(i):
    return "zqmark" + chr(97 + i // 26) + chr(97 + i % 26)


def replace_in(path, old, new):
    with open(path, "rb") as f:
        data = f.read()
    assert old.encode() in data, (path, old)
    return data.replace(old.encode(), new.encode(), 1)


def build(repo, n):
    """A repository holding n tasks titled `probe NN aaaaaaaa`, committed, and
    the branches the git cases switch to and merge."""
    os.makedirs(repo.root)
    subprocess.run(["git", "init", "-q", "-b", "main", repo.root], check=True)
    for k, v in (("user.name", "bench"), ("user.email", "bench@localhost"),
                 ("commit.gpgsign", "false"), ("core.autocrlf", "false")):
        repo.git("config", k, v)
    with open(os.path.join(repo.root, "README"), "w") as f:
        f.write("probe\n")
    repo.git("add", "README")
    repo.git("commit", "-q", "--no-verify", "-m", "root")
    repo.ank("init")
    tasks = []
    for i in range(n):
        _, out, _ = repo.ank("new", "task", "--title", f"probe {i:02d} {PLACEHOLDER}",
                             "--scope", "src/**", "--criteria", "a probe", "--no-verify")
        m = ID_RE.search(out)
        if not m:
            raise RuntimeError(f"no task id in: {out}")
        tasks.append(m.group(0))
    repo.git("add", "-A")
    repo.git("commit", "-q", "--no-verify", "-m", "corpus")
    return tasks


# ---------------------------------------------------------------- the cases
#
# Each takes (repo, task id, marker, ctx) and writes. `pre` runs before the
# "before" snapshot, after the settle. Returns nothing.


def git_branch_with(repo, branch, tid, mark, base="main"):
    repo.git("checkout", "-q", "-b", branch, base)
    data = replace_in(repo.path_of(tid), PLACEHOLDER, mark)
    with open(repo.path_of(tid), "wb") as f:
        f.write(data)
    repo.git("add", "-A")
    repo.git("commit", "-q", "--no-verify", "-m", branch)
    repo.git("checkout", "-q", base)


def c_git_merge(repo, tid, mark, ctx):
    repo.git("merge", "-q", "--no-ff", "--no-edit", "side")


def c_git_checkout(repo, tid, mark, ctx):
    repo.git("checkout", "-q", "alt")


def c_ank_edit(repo, tid, mark, ctx):
    repo.ank("edit", tid, "--title", f"probe {ctx['i']:02d} {mark}")


def c_ank_amend(repo, tid, mark, ctx):
    repo.ank("amend", tid, "--criteria", f"a probe {mark}")


def c_ank_new(repo, tid, mark, ctx):
    _, out, _ = repo.ank("new", "task", "--title", f"probe new {mark}", "--scope", "src/**",
                         "--criteria", "a probe", "--no-verify")
    ctx["target"] = ID_RE.search(out).group(0)


def c_in_place(repo, tid, mark, ctx):
    data = replace_in(repo.path_of(tid), PLACEHOLDER, mark + " saved")
    with open(repo.path_of(tid), "r+b") as f:
        f.truncate(0)
        f.write(data)


def c_in_place_same_size(repo, tid, mark, ctx):
    data = replace_in(repo.path_of(tid), PLACEHOLDER, mark)
    with open(repo.path_of(tid), "r+b") as f:
        f.write(data)


def c_write_rename(repo, tid, mark, ctx):
    p = repo.path_of(tid)
    data = replace_in(p, PLACEHOLDER, mark + " saved")
    tmp = os.path.join(os.path.dirname(p), "." + os.path.basename(p) + ".tmp")
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, p)


def c_backup_rename(repo, tid, mark, ctx):
    """vim's backupcopy=no: the original renamed to a backup, a new file
    written under the name, the backup removed."""
    p = repo.path_of(tid)
    data = replace_in(p, PLACEHOLDER, mark + " saved")
    os.replace(p, p + "~")
    with open(p, "wb") as f:
        f.write(data)
    os.remove(p + "~")


def c_touch_older(repo, tid, mark, ctx):
    st = os.stat(repo.path_of(tid))
    old = st.st_mtime_ns - 3600 * 10**9
    os.utime(repo.path_of(tid), ns=(st.st_atime_ns, old))


def c_same_size_mtime_back(repo, tid, mark, ctx):
    p = repo.path_of(tid)
    st = os.stat(p)
    data = replace_in(p, PLACEHOLDER, mark)
    with open(p, "r+b") as f:
        f.write(data)
    os.utime(p, ns=(st.st_atime_ns, st.st_mtime_ns))


def pre_same_second(repo, tid, mark, ctx):
    """A first in-place write, then the refresh that indexes it and writes the
    index: the case's write follows at once, in the same second."""
    p = repo.path_of(tid)
    data = replace_in(p, PLACEHOLDER, "bbbbbbbb")
    with open(p, "r+b") as f:
        f.write(data)
    repo.ank("status")


def c_same_second(repo, tid, mark, ctx):
    p = repo.path_of(tid)
    data = replace_in(p, "bbbbbbbb", mark)
    with open(p, "r+b") as f:
        f.write(data)
    ctx["mtime"] = os.stat(p).st_mtime_ns


def c_delete(repo, tid, mark, ctx):
    os.remove(repo.path_of(tid))


# (label, action, content changes, pre)
CASES = [
    ("git merge --no-ff", c_git_merge, True, None),
    ("git checkout <branch>", c_git_checkout, True, None),
    ("ank edit --title", c_ank_edit, True, None),
    ("ank amend --criteria", c_ank_amend, True, None),
    ("ank new task", c_ank_new, True, None),
    ("editor: in place, new size", c_in_place, True, None),
    ("editor: in place, same size", c_in_place_same_size, True, None),
    ("editor: write tmp + rename", c_write_rename, True, None),
    ("editor: rename to backup + write", c_backup_rename, True, None),
    ("touch: older mtime, no content", c_touch_older, False, None),
    ("in place, same size, mtime put back", c_same_size_mtime_back, True, None),
    ("in place, same size, same second", c_same_second, True, pre_same_second),
    ("rm", c_delete, True, None),
]


def settle(repo, pause):
    """A warm, steady index: a refresh, a pause past the clock's tick, and a
    second refresh that has nothing to do."""
    _, _, first = repo.ank("status")
    time.sleep(pause)
    _, _, r = repo.ank("status")
    return (first["hashed"], first["indexed"], r["hashed"], r["indexed"])


def found(repo, query):
    """The ids `find --json <query>` lists, with the counts of its refresh."""
    import json

    _, out, r = repo.ank("find", "--json", query, check=False)
    try:
        ids = {e["id"] for e in json.loads(out).get("results", [])}
    except ValueError:
        ids = set()
    return ids, r


def sees(repo, case, tid, mark):
    """Whether the verb after the write answers from the new bytes, with the
    counts of the refresh that verb ran."""
    if case == "rm":
        ids, r = found(repo, PLACEHOLDER)
        return tid not in ids, r
    if case.startswith("touch"):
        _, r = found(repo, PLACEHOLDER)
        return None, r
    ids, r = found(repo, mark)
    return tid in ids, r


def run_cases(a, ank):
    repo = Repo(os.path.join(a.work, "repo"), ank, os.path.join(a.work, "traces"))
    tasks = build(repo, len(CASES) + 2)
    # the git cases' branches: `side` merged into main, `alt` switched to
    git_branch_with(repo, "side", tasks[0], marker(0))
    with open(os.path.join(repo.root, "README"), "a") as f:
        f.write("main moves on\n")
    repo.git("commit", "-q", "--no-verify", "-am", "main moves")
    git_branch_with(repo, "alt", tasks[1], marker(1))
    repo.ank("status")

    note = notifier()
    rows = []
    for i, (label, act, changed, pre) in enumerate(CASES):
        tid, mark = tasks[i], marker(i)
        ctx = {"i": i, "target": tid}
        steady = settle(repo, a.settle)
        if pre:
            pre(repo, tid, mark, ctx)
        d0 = stat_of(repo.entities)
        f0 = stat_of(repo.path_of(tid))
        lw = repo.last_write()
        armed = None
        if note is not None:
            try:
                note.arm(repo.entities)
                armed = note
            except OSError:
                armed = None
        act(repo, tid, mark, ctx)
        events = armed.collect() if armed else None
        d1 = stat_of(repo.entities)
        tid = ctx["target"]
        f1 = stat_of(repo.path_of(tid))
        seen, r = sees(repo, label, tid, mark)
        row = {
            "case": label,
            "changed": changed,
            "dir": dir_changes(d0, d1),
            "file_inode": None if f0["inode"] is None or f1["inode"] is None else f0["inode"] != f1["inode"],
            "notify": None if events is None else len(events),
            "events": events,
            "hashed": r["hashed"],
            "indexed": r["indexed"],
            "ank_sees": bool(seen) if seen is not None else False,
            "steady": steady,
        }
        if "mtime" in ctx and lw is not None:
            row["mtime_minus_last_write_ns"] = ctx["mtime"] - lw
        rows.append(row)
    return repo, note, rows


# ---------------------------------------------------------------- stat counts


def count_stats(a, ank):
    """Files stat-ed by a warm `status` and `show <id>`, per corpus size."""
    runner = measure.Runner(ank, os.path.join(a.work, "traces-corpus"))
    rev = subprocess.run(["git", "-C", a.corpus_repo, "rev-parse", a.rev],
                         check=True, capture_output=True, text=True).stdout.strip()
    print(f"\n== stats per warm verb, {a.corpus_repo} at {rev}")
    head = ["corpus", "hot", "archived", "dirs", "status stat", "show stat"]
    lines = [head]
    for q in [int(x) for x in a.quarters.split(",")]:
        dest = os.path.join(a.work, f"corpus-q{q}")
        c = measure.build_corpus(os.path.abspath(a.corpus_repo), rev, dest, q)
        dirs = sum(
            os.path.isdir(os.path.join(dest, ".ank", d))
            for d in ("entities", "tasks", "adr", os.path.join("archive", "entities"))
        )
        got = {}
        for name, argv in (("status", ["status"]), ("show", ["show", a.id])):
            runner.once(dest, argv)  # warm
            got[name] = runner.best(dest, argv, 2)["stat"]
        lines.append([f"q{q}", str(c["hot"]), str(c["archived"]), str(dirs),
                      str(got["status"]), str(got["show"])])
        if not a.keep:
            shutil.rmtree(dest, ignore_errors=True)
    w = [max(len(l[i]) for l in lines) for i in range(len(head))]
    print("\n".join("  ".join(c.rjust(w[i]) for i, c in enumerate(l)) for l in lines))


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("work", help="a directory to create and work in; must not exist or be empty")
    p.add_argument("--ank", default=shutil.which("ank") or "ank", help="the ank binary (default: on PATH)")
    p.add_argument("--settle", type=float, default=1.1, help="seconds between a refresh and a write")
    p.add_argument("--corpus-repo", help="also count stats on clones of this repository")
    p.add_argument("--rev", default="HEAD", help="the commit of --corpus-repo")
    p.add_argument("--quarters", default="0,4", help="archive quarters moved hot, per corpus")
    p.add_argument("--id", default="TASK-9711fbfd3a0c", help="the entity for show")
    p.add_argument("--keep", action="store_true", help="keep the repositories")
    a = p.parse_args(argv)

    if os.path.exists(a.work) and os.listdir(a.work):
        p.error(f"{a.work} exists and is not empty; name a fresh work directory")
    a.work = os.path.abspath(a.work)
    os.makedirs(a.work, exist_ok=True)
    ank = os.path.abspath(a.ank) if os.path.sep in a.ank or (os.altsep and os.altsep in a.ank) else a.ank
    version = subprocess.run([ank, "--version"], capture_output=True, text=True).stdout.strip()
    gitv = subprocess.run(["git", "--version"], capture_output=True, text=True).stdout.strip()
    print(f"ank {version} ({ank})")
    print(f"{gitv}; python {sys.version.split()[0]}; platform {sys.platform}; "
          f"filesystem {filesystem(a.work)}")
    try:
        repo, note, rows = run_cases(a, ank)
        print(f"notifier: {note.name if note else 'none on this platform'}")
        print(f"settle {a.settle}s between a refresh and each write\n")
        print(table(rows))
        unsteady = [f"{r['case']} {r['steady']}" for r in rows if r["steady"][2:] != (0, 0)]
        if unsteady:
            print("\nindex not steady before (hashed, indexed of the two settling refreshes): "
                  + "; ".join(unsteady))
        for r in rows:
            if "mtime_minus_last_write_ns" in r:
                print(f"\nsame second: the write's mtime is {r['mtime_minus_last_write_ns']} ns after "
                      "the index's recorded last write")
        print("\nnotifier events per case:")
        for r in rows:
            ev = r["events"]
            print(f"  {r['case']}: {'-' if ev is None else ', '.join(f'{m:#x} {n}'.strip() for m, n in ev) or 'none'}")
        if a.corpus_repo:
            count_stats(a, ank)
    finally:
        if not a.keep:
            for n in os.listdir(a.work):
                shutil.rmtree(os.path.join(a.work, n), ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
