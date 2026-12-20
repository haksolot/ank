---
id: LOG-ddec455aa741
type: log
title: "Red, at e339f89c: unit test the_hot_reads_of_files_read_the_same_pages_whatever_the_archive_holds"
created: 2026-12-20T19:49:01Z
author: claude-code/opus-5.5+task-f2bc-hot-rows
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
about: TASK-f2bc939dad7d
seq: 1
schema: 4
version: 1
---

 counts pages SQLite reads (SQLITE_DBSTATUS_CACHE_MISS, cache dropped before each read) on 20 hot files with 0 vs 5000 archived rows in files: known_files at open 5 -> 153 pages, files_digest (status's verdict key) 3 -> 212, modified_since (context --since) 4 -> 152, schema_ahead 2 -> 3. Plan: files becomes WITHOUT ROWID keyed on path (index schema 17 -> 18), so the hot rows are contiguous B-tree ranges and a range predicate (path < 'archive/entities/' OR path >= 'archive/entities0') reads only their pages whatever order rows were inserted in; a rowid table puts hot and archived rows on shared pages as done appends both. files_digest keeps the archive in the verdict key through a generation counter in meta that triggers on files move whenever an archived row is inserted, deleted or rehashed, since non-asking opens can delete an archived row too (upsert of a hot copy).
