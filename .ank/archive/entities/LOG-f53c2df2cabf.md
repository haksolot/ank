---
id: LOG-f53c2df2cabf
type: log
title: "Linux table, measured at c9ed9468 (main with TASK-af4c904627be, PR #933), ank 0.9.5 release build"
created: 2026-12-20T20:13:35Z
author: claude-code/opus-5.5+task-9711-stat-walk
scope:
  - bench/stat-walk/**
  - .github/workflows/probe-stat-walk.yml
about: TASK-9711fbfd3a0c
seq: 3
schema: 4
version: 1
---

 copied out of target/, ext4, git 2.47.3, python 3.13.5, by python3 bench/stat-walk/probe.py <work> --ank <copy> --corpus-repo . --rev c9ed9468 (settle 1.1 s). Per case: content changed / .ank/entities mtime, size, inode / written file's inode / inotify events on the directory / next refresh hashed, indexed / ank sees (find --json on the marker the write put in) / would MISS: directory, notifier, refresh.
- git merge --no-ff: changed / mtime MOVED, size same, inode same / file inode same (git unlinks and recreates: inotify DELETE CREATE; ext4 reused the freed inode) / 4 / 2,1 / yes / dir ok, notify ok, refresh ok
- git checkout <branch>: changed / MOVED,same,same / moved / 8 / 2,2 / yes / ok ok ok
- ank edit --title: changed / MOVED,same,same / moved (lock, tmp, rename; plus a LOG entry) / 16 / 2,1 / yes / ok ok ok
- ank amend --criteria: same as edit: MOVED / moved / 16 / 2,1 / yes / ok ok ok
- ank new task: MOVED / new / 16 / 0,0 (ank indexed it itself) / yes / ok ok ok
- editor in place, new size (truncate+write): changed / same,same,same / same / 2 / 1,1 / yes / dir MISS, notify ok, refresh ok
- editor in place, same size: changed / same,same,same / same / 2 / 2,1 / yes / dir MISS, ok, ok
- editor write tmp + rename: MOVED / moved / 5 / 2,1 / yes / ok ok ok
- editor rename to backup + write (vim backupcopy=no): MOVED / moved / 6 / 2,1 / yes / ok ok ok
- touch older mtime, no content: same / same,same,same / same / 1 (ATTRIB) / 2,0 / n/a
- in place, same size, mtime put back: changed / same,same,same / same / 3 / 0,0 / NO / dir MISS, notify ok, refresh MISS (the stat hole ADR-1556aaffe0c5 accepts; ctime would catch it on Unix)
- in place, same size, same second as the last refresh: changed / same,same,same / same / 2 / 1,1 / yes / dir MISS, ok, ok
- rm: MOVED / - / 1 / 1,0 / yes / ok ok ok
So on ext4 the directory's size never moves and its inode never moves; only its mtime does, and only for a write that creates, removes or renames an entry. Every in-place write (any editor that truncates and writes: VS Code's default save, nano, vim with backupcopy=yes, a shell redirection) leaves the directory still: 4 of the 12 content-changing cases. inotify on the directory saw all 13 cases, the touch included.
Stats per warm verb (ANK_INDEX_REFRESHED, last of 2 runs after a warming run), corpora of this repository at c9ed9468: q0 1167 hot / 3456 archived: status 1167, show <id> 4623; q4 4623 hot / 0 archived: status 4623, show 4623; 2 directories walked (entities, archive/entities).
