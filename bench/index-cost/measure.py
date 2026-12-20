#!/usr/bin/env python3
"""What a read verb costs per hot entity file, counted (TASK-2e2a2d0f1f97).

    python3 bench/index-cost/measure.py <repo> <work-dir> [--ank PATH]

Clones <repo> four times under <work-dir>, a directory the caller names and
that must not exist yet, and builds four corpora: the repository as it is, and
with a quarter, a half and all of `.ank/archive/entities` moved back under
`.ank/entities` and committed. On each, with a warm index, it runs the read
verbs and prints per verb what the process did, counted:

  stat     files the index refresh saw (hashed + unchanged + unreadable),
           summed over every refresh, from ANK_INDEX_REFRESHED
  hash     files a refresh hashed, from ANK_INDEX_REFRESHED
  parse    entity files parsed, from ANK_TRACE_READS (`entity` lines)
  open     index openings, from ANK_TRACE_READS (`index` lines)
  git      git processes, from GIT_TRACE (`built-in:` and `exec:` lines)
  syscr    read system calls, and
  rchar    bytes read, from /proc/self/io of this script before and after it
           reaps the verb, minus the same for an empty process: the verb and
           the git children it reaped; Linux only, `-` elsewhere
  ms       wall milliseconds, the best of --reps, a ratio between rows and
           never a bound (ADR-cc65f1388a71)

then the same for the first verb on a deleted index, and the least-squares
slope of each count per hot file across the four corpora.

Standard library only, outside the cargo workspace, and never run in CI: it
measures one machine, and its numbers are kept in the task's log.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time

METRICS = ("stat", "hash", "parse", "open", "git", "syscr", "rchar", "ms")


# ---------------------------------------------------------------- parsing


def parse_refreshed(text):
    """Sum the lines ANK_INDEX_REFRESHED appends, one per refresh."""
    out = {"refreshes": 0, "stated": 0, "hashed": 0, "indexed": 0}
    for line in text.splitlines():
        fields = dict(f.split("=", 1) for f in line.split() if "=" in f)
        if not fields:
            continue
        n = {k: int(v) for k, v in fields.items()}
        out["refreshes"] += 1
        out["hashed"] += n.get("hashed", 0)
        out["indexed"] += n.get("indexed", 0)
        out["stated"] += n.get("hashed", 0) + n.get("unchanged", 0) + n.get("unreadable", 0)
    return out


def parse_trace_reads(text):
    """Count the `entity <path>` and `index <path>` lines of ANK_TRACE_READS."""
    entities = [l[len("entity ") :] for l in text.splitlines() if l.startswith("entity ")]
    opens = sum(1 for l in text.splitlines() if l.startswith("index "))
    return {"parsed": len(entities), "distinct": len(set(entities)), "opens": opens}


def count_git(text):
    """Git processes in a GIT_TRACE file: each built-in announces itself once,
    and an external one is announced by the `exec:` line of the git that
    starts it."""
    return sum(
        1 for l in text.splitlines() if " trace: built-in: " in l or " trace: exec: " in l
    )


def select_fraction(names, quarters):
    """`quarters` quarters of `names`, spread over their sorted order and
    nested: the quarter is inside the half, the half inside the whole."""
    keep = {0: (), 1: (0,), 2: (0, 2), 3: (0, 1, 2), 4: (0, 1, 2, 3)}[quarters]
    return [n for i, n in enumerate(sorted(names)) if i % 4 in keep]


def slope(xs, ys):
    """Least-squares slope of ys over xs."""
    n = len(xs)
    mx, my = sum(xs) / n, sum(ys) / n
    den = sum((x - mx) ** 2 for x in xs)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / den if den else 0.0


def io_delta(before, after, empty):
    """What a reaped child added to this process's accounting, less what an
    empty child adds (its loader, and this script's own reading of /proc)."""
    return {k: after[k] - before[k] - empty[k] for k in empty}


# ---------------------------------------------------------------- running


def self_io():
    try:
        with open("/proc/self/io") as f:
            d = dict(l.split(":") for l in f)
    except OSError:
        return None
    return {"syscr": int(d["syscr"]), "rchar": int(d["rchar"])}


def git(cwd, *args, env=None):
    subprocess.run(["git", *args], cwd=cwd, check=True, env=env, stdout=subprocess.DEVNULL)


def base_env():
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("GIT_TRACE", "ANK_INDEX_", "ANK_TRACE_", "ANK_GUARD"))
    }
    env["ANK_AGENT"] = "bench/index-cost"
    env["NO_COLOR"] = "1"
    return env


class Runner:
    def __init__(self, ank, traces):
        self.ank = ank
        self.traces = traces
        os.makedirs(traces, exist_ok=True)
        self.empty = None
        if self_io() is not None:
            samples = []
            for _ in range(5):
                a = self_io()
                subprocess.run(["true"])
                b = self_io()
                samples.append({k: b[k] - a[k] for k in a})
            self.empty = {k: min(s[k] for s in samples) for k in samples[0]}

    def once(self, cwd, argv):
        paths = {n: os.path.join(self.traces, n) for n in ("refreshed", "reads", "git")}
        for p in paths.values():
            if os.path.exists(p):
                os.remove(p)
        env = base_env()
        env["ANK_INDEX_REFRESHED"] = paths["refreshed"]
        env["ANK_TRACE_READS"] = paths["reads"]
        env["GIT_TRACE"] = paths["git"]
        out = os.path.join(self.traces, "stdout")
        with open(out, "wb") as so, open(out + ".err", "wb") as se:
            before = self_io()
            t0 = time.perf_counter()
            code = subprocess.run([self.ank, *argv], cwd=cwd, env=env, stdout=so, stderr=se).returncode
            ms = (time.perf_counter() - t0) * 1000
            after = self_io()

        def read(p):
            try:
                with open(p, encoding="utf-8", errors="replace") as f:
                    return f.read()
            except FileNotFoundError:
                return ""

        r = parse_refreshed(read(paths["refreshed"]))
        t = parse_trace_reads(read(paths["reads"]))
        row = {
            "exit": code,
            "stat": r["stated"],
            "hash": r["hashed"],
            "refreshes": r["refreshes"],
            "parse": t["parsed"],
            "distinct": t["distinct"],
            "open": t["opens"],
            "git": count_git(read(paths["git"])),
            "ms": ms,
        }
        if before is not None and self.empty is not None:
            row.update(io_delta(before, after, self.empty))
        return row

    def best(self, cwd, argv, reps, prepare=None):
        """Run `reps` times; counts from the last run (flagged when they
        varied), wall the best of all."""
        rows = []
        for _ in range(reps):
            if prepare:
                prepare()
            rows.append(self.once(cwd, argv))
        last = dict(rows[-1])
        last["ms"] = min(r["ms"] for r in rows)
        stable = ("stat", "hash", "parse", "open", "git")
        last["varied"] = any(r[k] != rows[0][k] for r in rows for k in stable)
        return last


def build_corpus(repo, rev, dest, quarters):
    git(None, "clone", "--quiet", "--no-hardlinks", "--no-checkout", repo, dest)
    git(dest, "checkout", "--quiet", "-b", "bench-index-cost", rev)
    git(dest, "config", "commit.gpgsign", "false")
    git(dest, "config", "user.name", "bench")
    git(dest, "config", "user.email", "bench@localhost")
    archive = os.path.join(dest, ".ank", "archive", "entities")
    names = os.listdir(archive) if os.path.isdir(archive) else []
    moved = select_fraction(names, quarters)
    for i in range(0, len(moved), 200):
        chunk = [os.path.join(".ank", "archive", "entities", n) for n in moved[i : i + 200]]
        git(dest, "mv", *chunk, os.path.join(".ank", "entities"))
    if moved:
        git(dest, "commit", "--quiet", "--no-verify", "-m", f"bench: {len(moved)} archived files moved hot")
    hot = sum(1 for n in os.listdir(os.path.join(dest, ".ank", "entities")) if n.endswith(".md"))
    return {"moved": len(moved), "hot": hot, "archived": len(names) - len(moved)}


def delete_index(cwd):
    d = os.path.join(cwd, ".ank")
    for n in os.listdir(d):
        if n.startswith("index.db"):
            os.remove(os.path.join(d, n))


def verbs(a):
    return [
        ("status", ["status"]),
        ("context", ["context"]),
        ("context <path>", ["context", a.path]),
        ("find <word>", ["find", a.word]),
        ("find --json", ["find", "--json"]),
        ("show <id>", ["show", a.id]),
        ("log <id>", ["log", a.id]),
        ("scope <path>", ["scope", a.path]),
        ("graph", ["graph"]),
        ("check", ["check"]),
        ("review", ["review"]),
    ]


# ---------------------------------------------------------------- output


def fmt(v):
    if v is None:
        return "-"
    if isinstance(v, float):
        return f"{v:.0f}"
    return str(v)


def table(rows, first="verb"):
    """rows: list of (label, dict). Plain text, aligned."""
    head = [first, "exit", *METRICS]
    lines = [head] + [
        [label + ("*" if r.get("varied") else ""), fmt(r.get("exit")), *(fmt(r.get(m)) for m in METRICS)]
        for label, r in rows
    ]
    w = [max(len(l[i]) for l in lines) for i in range(len(head))]
    return "\n".join(
        "  ".join(c.ljust(w[i]) if i == 0 else c.rjust(w[i]) for i, c in enumerate(l)) for l in lines
    )


def slope_table(corpora, names):
    xs = [c["hot"] for c in corpora]
    head = ["verb (per hot file)", *METRICS]
    lines = [head]
    for name in names:
        cells = [name]
        for m in METRICS:
            ys = [c["verbs"][name].get(m) for c in corpora]
            if any(y is None for y in ys):
                cells.append("-")
                continue
            s = slope(xs, ys)
            cells.append(f"{s:.4f}" if m != "rchar" else f"{s:.0f}")
        lines.append(cells)
    w = [max(len(l[i]) for l in lines) for i in range(len(head))]
    return "\n".join(
        "  ".join(c.ljust(w[i]) if i == 0 else c.rjust(w[i]) for i, c in enumerate(l)) for l in lines
    )


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("repo", help="the repository to clone")
    p.add_argument("work", help="a directory to create and work in; must not exist")
    p.add_argument("--ank", default=shutil.which("ank") or "ank", help="the ank binary (default: on PATH)")
    p.add_argument("--rev", default="HEAD", help="the commit of <repo> to measure (default: HEAD)")
    p.add_argument("--reps", type=int, default=3, help="runs per verb, after one warming run")
    p.add_argument("--id", default="TASK-2e2a2d0f1f97", help="the entity for show and log")
    p.add_argument("--path", default="crates/ank-cli/src/index.rs", help="the path for context and scope")
    p.add_argument("--word", default="index", help="the query for find")
    p.add_argument("--quarters", default="0,1,2,4", help="archive quarters moved hot, per corpus")
    p.add_argument("--json", dest="json_out", help="also write every row to this file")
    p.add_argument("--keep", action="store_true", help="keep the clones")
    a = p.parse_args(argv)

    if os.path.exists(a.work) and os.listdir(a.work):
        p.error(f"{a.work} exists and is not empty; name a fresh work directory")
    os.makedirs(a.work, exist_ok=True)
    ank = os.path.abspath(a.ank) if os.path.sep in a.ank else a.ank
    rev = subprocess.run(
        ["git", "-C", a.repo, "rev-parse", a.rev], check=True, capture_output=True, text=True
    ).stdout.strip()
    version = subprocess.run([ank, "--version"], capture_output=True, text=True).stdout.strip()
    print(f"repo {os.path.abspath(a.repo)} at {rev}")
    print(f"ank {version} ({ank})")
    print(f"platform {sys.platform}, {a.reps} reps per verb after one warming run, wall = best\n")

    runner = Runner(ank, os.path.join(a.work, "traces"))
    vs = verbs(a)
    corpora = []
    try:
        for q in [int(x) for x in a.quarters.split(",")]:
            dest = os.path.join(a.work, f"corpus-q{q}")
            c = build_corpus(os.path.abspath(a.repo), rev, dest, q)
            c["quarters"] = q
            # first verb on a deleted index: no index exists yet in a fresh clone
            c["cold"] = runner.best(dest, vs[0][1], a.reps, prepare=lambda: delete_index(dest))
            c["verbs"] = {}
            for name, args in vs:
                runner.once(dest, args)  # warm
                c["verbs"][name] = runner.best(dest, args, a.reps)
            corpora.append(c)
            print(
                f"== corpus {q}/4 of the archive moved hot: {c['hot']} hot files, "
                f"{c['archived']} archived ({c['moved']} moved)"
            )
            rows = [(n, c["verbs"][n]) for n, _ in vs] + [(f"{vs[0][0]} (deleted index)", c["cold"])]
            print(table(rows))
            print()
            sys.stdout.flush()
        if len(corpora) > 1:
            print(f"== slope per hot file, least squares over {[c['hot'] for c in corpora]}")
            print(slope_table(corpora, [n for n, _ in vs]))
            print(
                slope_table(
                    [{"hot": c["hot"], "verbs": {"status (deleted index)": c["cold"]}} for c in corpora],
                    ["status (deleted index)"],
                ).split("\n", 1)[1]
            )
        if a.json_out:
            with open(a.json_out, "w") as f:
                json.dump({"rev": rev, "ank": version, "corpora": corpora}, f, indent=1)
    finally:
        if not a.keep:
            for c in os.listdir(a.work):
                if c.startswith("corpus-"):
                    shutil.rmtree(os.path.join(a.work, c), ignore_errors=True)
    print("\n* a count that varied between reps; the last run is shown")
    return 0


if __name__ == "__main__":
    sys.exit(main())
