---
id: LOG-bd46ac8e61f9
type: log
title: Phase owning the slope of status and of find, at 639de4ee, by counts from a local instrumented
created: 2026-12-20T17:38:27Z
author: claude-code/opus-5.5+task-2e2a-index-cost
scope:
  - bench/index-cost/**
about: TASK-2e2a2d0f1f97
seq: 3
schema: 4
version: 1
---

 build (never committed: notes at phase boundaries reading /proc/thread-self/io, the main thread's own read syscalls and bytes, and the rows each query returned), on the four corpora 1153/2008/2862/4570 hot.
- Startup's schema-ahead warning, before the index is opened ("something else": neither the walk, nor the files table, nor the rows): read syscalls 1161/2016/2870/4578 = hot + 8 exactly, at all four sizes and for status, find <word> and find --json alike; rchar 2.58/3.40/4.19/5.71 MB, ~915 B per hot file against an average moved file of 1756 B, so a head read of every hot entity file, which ANK_TRACE_READS does not see because it is not a parse. This is the whole of the syscr slope (~1.0 per hot file) of every read verb in the table, show and log included.
- The directory walk and stats (scan): 8 read syscalls at every size, so no file is read; one stat per hot file (stat = hot in the table, hash = 0). It carries a slope in wall only (ratio): status 18/34/29/200 ms under load.
- The read of the files table (known_files): 144-150 syscr, ~570 KB, 4570 rows at every size: constant in the hot count, because it reads the archive's rows too and filters them after.
- The rows a verb materialises: status, find <word> and find --json each run one query returning every hot row, n = 1153/2008/2862/4570, at a constant 764-769 syscr and ~3.1 MB (page reads of the whole db); find <word> then runs the FTS search, 58/100/147/226 rows. So rows grow 1:1 with hot files, syscalls do not.
- Already skipped: no warm refresh hashes or re-reads a file (hash = 0 at every size): the stat (size/mtime/inode) vouches for it, not a digest.
