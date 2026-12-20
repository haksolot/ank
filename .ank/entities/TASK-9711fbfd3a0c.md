---
id: TASK-9711fbfd3a0c
type: task
slug: whether-a-warm-verb-can-skip-stat-ing-every-hot
title: Whether a warm verb can skip stat-ing every hot file, measured for each way an entity file is written, and what would vouch for an unchanged tree
created: 2026-12-20T17:45:30Z
author: haksolot@vmi3223161
status: done
scope:
  - bench/stat-walk/**
blocked_by: [TASK-af4c904627be]
done_criteria: |
  bench/stat-walk/ holds a committed script, python3 standard library only and never run in CI, that writes an entity file in each way it can be written in practice (ank's own writes, git checkout and merge, an editor's in-place save, an editor's write-and-rename, a touch with an older mtime, a write within the same second as the last refresh) on Linux, and reports for each whether the directory's mtime, size or inode changes and whether ank's current refresh sees the change. Run on Linux at a commit the log names, and on macOS and Windows runners through a temporary probe workflow removed before the task closes, the log carries the table per platform. It ends with each candidate that would let a warm verb skip the per-file stat (the directory's metadata vouching, a resident ank watch vouching, a packed listing), the cases each would miss, and the stats it would save on show <id> and status at 1,153 and 4,570 hot files; no change to crates/ is part of this task, and the choice is an ADR for Sean.
criteria_by: creator
proof:
  - type: commit
    ref: 94687173c24eab9eead5ec9fb33c3e8ef7c31925
    criteria: bc641291638b
    via: submitted
schema: 4
version: 5
---

Candidate 3 of LOG-b16d2ad378e7. An in-place write does not change a directory's mtime, which is why this is measured before anything is built on it.
