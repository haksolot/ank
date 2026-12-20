---
id: LOG-abf0f1277e6b
type: log
title: show <id> and log <id> quantified, same instrumented build (crates/ unchanged on main from 8e7de2d0
created: 2026-12-20T17:41:13Z
author: claude-code/opus-5.5+task-2e2a-index-cost
scope:
  - bench/index-cost/**
about: TASK-2e2a2d0f1f97
seq: 5
schema: 4
version: 1
---

 to bdd79889), corpora 1156/2011/2865/4573 hot (this branch's three new logs make hot +3), 5 runs, main thread's own counts:
- startup's schema-ahead read: 1164/2019/2873/4581 read syscalls = hot + 8, rchar 2.59/3.41/4.20/5.72 MB. Share of the main thread's read syscalls: show 1164/2236 = 52% -> 4581/5645 = 81%; log 1164/1469 = 79% -> 4581/4881 = 94%. It is the only phase of show and log that grows with the hot count.
- everything else in show is fixed by the whole corpus, not the hot part, because show and log open with the archive: the walk stats 4573 files at every size (8 syscr), known_files reads 4573 rows (144-150 syscr), show then materialises every row of the corpus, n = 4573 at every size (769-773 syscr, ~3.1 MB) before the 5 rows it prints from; log reads only its 5 rows (18 syscr).
- So for reading one named entity: removing the schema-ahead read (candidate 1) cuts show from 5645 to ~1072 main-thread read syscalls at 4573 hot and makes it flat in the hot count; what remains then scales with the whole corpus (one stat per file, archive included, and show's all-rows query), which candidates 2 and 3 address and archiving does not. Wall, ratio only under load: schema-ahead 45 -> 205 ms of show.
