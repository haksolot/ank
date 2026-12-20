---
id: LOG-b16d2ad378e7
type: log
title: What would make a read verb's cost independent of the hot file count, each candidate with its count
created: 2026-12-20T17:38:38Z
author: claude-code/opus-5.5+task-2e2a-index-cost
scope:
  - bench/index-cost/**
about: TASK-2e2a2d0f1f97
seq: 4
schema: 4
version: 1
---

 (measured at 639de4ee, nothing changed in crates/ by this task):
1. Answer schema-ahead from the index instead of reading every hot file at startup (e.g. the highest schema seen, recorded by the refresh that already parses each changed file). Removes hot + 8 -> ~8 read syscalls and ~915 B per hot file from every verb: it is the entire syscr slope (1.00-1.32 per hot file) of status, context, find, show, log, scope and graph. The largest single lever, and it needs no change to how entities are stored.
2. Materialise only the rows a verb answers with: status, find <word> and find --json each read every hot row (n = hot: 1153 -> 4570), find <word> then searches 58 -> 226 rows. An aggregate or filtered query makes n independent of the corpus; syscalls of that query are already constant (764-769), so this is CPU and allocation, visible only in wall (ratio).
3. Stop stat-ing every hot file on a warm open: stat = hot (1.0 per hot file) on every verb, with 8 read syscalls and hash = 0, so the walk is metadata only. Candidates: let the directory's own mtime/size vouch for an unchanged listing and stat files only when it moved (valid only if every edit changes the directory, which an in-place write does not: not measured here), or let a resident watcher (ank watch) vouch. Packing entities git-style would replace these N stats by one, and is the only candidate that touches storage; on these counts it addresses the third of the three slopes, not the first.
4. Not a slope in the hot count, but in the whole corpus: known_files reads every files row, archive included (4570 rows, ~570 KB, 144-150 syscr at every size), and filters the archive after; a WHERE on the query keeps a large archive from costing hot verbs.
Not verified: macOS and Windows (no /proc accounting there, the script prints '-'); wall slopes, which the parallel worker's load makes unusable as costs.
