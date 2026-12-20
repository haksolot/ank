---
id: LOG-bcbdb46289ee
type: log
title: Candidates that would let a warm verb skip the per-file stat, against the tables above
created: 2026-12-20T20:18:47Z
author: claude-code/opus-5.5+task-9711-stat-walk
scope:
  - bench/stat-walk/**
  - .github/workflows/probe-stat-walk.yml
about: TASK-9711fbfd3a0c
seq: 6
schema: 4
version: 1
---

 (LOG-f53c2df2cabf, LOG-613fcd3c172a). Stats today, counted on all three runners: status stats every hot file (1167 at q0, 4628 at q4; 1153 and 4570 at 639de4ee in TASK-2e2a2d0f1f97); show <id> stats the whole corpus, archive included, at every size (4628; 4570 then). On Windows each of those is also an open of the file, since inode_of reads the file index through a handle: not counted, no syscall counter there.
1. The directory's metadata vouching (stat .ank/entities and archive/entities, walk only when one moved): leaves 1 stat on status, 2 on show. Saves 1152 / 4569 on status and 4568 on show at 1153 / 4570 hot (1166 / 4627 and 4626 at 1167 / 4628). Misses, on all three platforms: every in-place write (truncate+write at a new size, at the same size, in the same second) and the in-place write with the mtime put back: 4 of 12 content-changing cases. Only the mtime moves (size moved only on macOS for ank's own writes, inode never). An in-place save is what VS Code, nano and a shell redirection do, so this candidate is unsound alone: it is a stale row, not a slower answer.
2. A resident watcher vouching: 0 stats, so saves all of them (1153 / 4570 status, 4570 show), replaced by asking the watcher. An OS subscription saw all 13 cases on Linux (inotify) and Windows (ReadDirectoryChangesW), including the mtime-put-back write the stat misses; on macOS a kqueue on the directory missed the same 4 in-place cases as the directory's mtime, so it needs FSEvents with file events (not measured, not reachable from the Python standard library). What it misses by construction, not measured here: anything written while it is not running or before it armed, a dropped queue (IN_Q_OVERFLOW, an RDCW buffer overflow), and a second directory (archive) it does not watch. ank watch as built is a poll every 500 ms running the same stat walk (ank-daemon DEFAULT_INTERVAL, a subscription declined as a third-party crate under §13): it can vouch for nothing written in its last interval, so it saves no stat on a verb that must answer from the current tree.
3. A packed listing (entities packed into one file git-style): 1 stat on status, 2 on show: saves 1152 / 4569 and 4568, like candidate 1. It inherits the per-file stat's one miss (an in-place write at the same size with the mtime put back, the refresh column, MISS on all three platforms) on one file, with no directory to trust; but it is the only candidate that changes storage: every editor save and every git merge would touch the pack and not an entity file, which is what this table cannot measure and what one file per entity exists for.
Also from the tables: ctime, which utime cannot set, would close the mtime-put-back miss of today's refresh on Linux and macOS. The choice between these is an ADR for Sean; none is built here and crates/ is unchanged by this task.
