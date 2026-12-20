---
id: LOG-4628a0ca2fd9
type: log
title: Before/after on the four corpora of bench/index-cost (measure.py at rev 80695014 for both, absolute
created: 2026-12-20T21:45:15Z
author: claude-code/opus-5.5+task-46ca-answer-rows
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/status.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/tests/**
  - crates/ank-contract/src/env.rs
  - crates/ank-contract/tests/environment_page.rs
  - docs/environment.md
about: TASK-46cab6290288
seq: 6
schema: 4
version: 1
---

 work dir, 3 reps, Linux), release builds of d6151617 (before) and 00bf12a9 (after). ENTITY ROWS READ, hot 1163/2038/2912/4661: before = the rows the old queries returned on the same index (index.all() = hot; find <word> = hot + search hits; find <word> --json adds one revision row per hot entity), after = ANK_INDEX_ROWS. status and status --json: 1163/2038/2912/4661 -> 4/4/4/4 (the titles of the 2 live claims the clones carry, and the 2 counts). find index: 1225/2150/3077/4909 -> 64/114/167/250 (hits 62/112/165/248, plus the 2 claimed rows). find index --json: 2388/4188/5989/9570 -> 148/289/426/672 (hits, claimed rows, and the revision rows of the hits and their log entries). find --json, left as it is: 2326/4076/5824/9322 both. WHOLE VERBS from measure.py, before -> after, at 1163/2038/2912/4661 hot: find <word> rchar 4269/4372/4466/4716 KB -> 1472/1652/1730/1951 KB, syscr 1848/1873/1983/2013 -> 1188/1221/1182/1344; status rchar 3882/4111/4353/4750 -> 3816/4050/4291/4705 KB, syscr 1790/1846/1890/1990 -> 1777/1824/1873/1970, i.e. status's bytes barely move: what is left is files_digest (every hot path,hash of files, the verdict key) and SQLite reading the entities pages for the COUNT and the created scan, which return 1 and 0 rows but are not index-only; a follow-up could carry that. find --json, context, show, graph, check: rchar identical, syscr within run noise. git processes per verb identical on all four corpora: status 8, find <word> 6, find --json 6, context 6, show 4, graph 4, check 24/24/24/21. ms is the best of 3 on a loaded box, a ratio only: find <word> 78/97/127/189 -> 86/121/116/165, status 84/80/89/135 -> 73/78/83/119. Found on the way: 53 hot log entries carry created to the minute (YYYY-MM-DDThh:mmZ); status's future-dated candidate query returned them every run until 00bf12a9 read that form as canonical (status rows 4/19/27/57 -> 4/4/4/4). Not verified: macOS and Windows (no /proc; the binary tests run there in CI).
