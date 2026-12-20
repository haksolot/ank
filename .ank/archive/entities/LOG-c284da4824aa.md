---
id: LOG-c284da4824aa
type: log
title: Preliminary, at 80b0655b with a local instrumented build (bench notes reading /proc/thread-self/io
created: 2026-12-20T17:20:38Z
author: claude-code/opus-5.5+task-2e2a-index-cost
scope:
  - bench/index-cost/**
about: TASK-2e2a2d0f1f97
seq: 1
schema: 4
version: 1
---

 and row counts at phase boundaries, never committed), corpora of 1153 and 4566 hot files. The per-hot-file read syscalls of every read verb (slope ~1.0 syscr and ~900 B rchar per hot file on status..graph) are NOT the index: they are startup's warn_if_schema_ahead, before the index opens: main thread syscr 1161 -> 4574 (delta 3413 = exactly the 3413 files moved hot), rchar 2.58 MB -> 5.70 MB (~914 B per moved file, whose average size is 1756 B, so a head read), invisible to ANK_TRACE_READS. Then, status: known_files reads the files table at a constant 144-150 syscr / ~570 KB (4566 rows in both: archive rows included, then filtered); the scan does 8 read syscalls whatever the size (stats only); the verb's query materialises every hot row (rows 1153 -> 4566) at a constant ~765 syscr / 3.1 MB (whole db pages). find <word>: the same all-rows query (1153 -> 4566) before the FTS search (57 -> 223 rows). Wall per phase, as a ratio only: schema-ahead 24 -> 133 ms, scan 24 -> 97, all-rows query 24 -> 109.
