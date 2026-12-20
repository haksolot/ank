---
id: LOG-613fcd3c172a
type: log
title: "macOS and Windows tables, run 50674361486 of the temporary probe workflow on draft PR #938 (job"
created: 2026-12-20T20:18:24Z
author: claude-code/opus-5.5+task-9711-stat-walk
scope:
  - bench/stat-walk/**
  - .github/workflows/probe-stat-walk.yml
about: TASK-9711fbfd3a0c
seq: 5
schema: 4
version: 1
---

 156365411081 macOS, 156365410815 Windows, 156365411141 Ubuntu), at 002cb5cb (the PR's merge of b5ce74fe into main c9ed9468), ank 0.9.5 release build, git 2.56.1. Same 13 cases, same columns as the Linux entry (dir mtime/size/inode; notify; hashed,indexed; ank sees; would MISS dir/notify/refresh).
macOS, apfs, python 3.15.3, notifier = kqueue on the directory's vnode (FSEvents, which reports files, is not reachable from the standard library: not measured):
- git merge, git checkout, editor tmp+rename, rename-to-backup, rm: dir mtime MOVED (size same, inode same), file inode moved, kqueue 1 event (NOTE_WRITE), refresh sees: ok ok ok
- ank edit, amend, new: dir mtime MOVED and size MOVED, kqueue 1, refresh sees: ok ok ok
- editor in place new size, in place same size, same second: dir same/same/same, kqueue 0, refresh sees: dir MISS, notify MISS, refresh ok
- in place same size mtime put back: dir same, kqueue 0, hashed 0, not seen: MISS MISS MISS
- touch older mtime: dir same, kqueue 0, n/a
Windows, NTFS (the probe could not name it), python 3.12.10, notifier = ReadDirectoryChangesW (first batch counted):
- git merge, checkout, edit, new, tmp+rename, rename-to-backup, rm: dir mtime MOVED, size same (amend alone also moved size), inode same, file index moved, notifier >= 1: ok ok ok
- in place new size, same size, same second: dir same/same/same, notifier 1 (action 3, MODIFIED), refresh sees: dir MISS, notify ok, refresh ok
- mtime put back: dir same, notifier 1, hashed 0, not seen: dir MISS, notify ok, refresh MISS
- touch older mtime: dir same, notifier 1, n/a
Ubuntu runner (ext4, python 3.14.4): identical to the local Linux entry, case for case, inotify counts included.
Stats per warm verb on all three runners, identical: q0 1167 hot / 3461 archived: status 1167, show 4628; q4 4628 hot: status 4628, show 4628. On every platform the same-second write landed 2.5-3.4 s after the recorded last_write (the lag of LOG-59a290c2796b, on all three).
