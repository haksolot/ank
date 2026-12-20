---
id: TASK-2e2a2d0f1f97
type: task
slug: what-a-read-verb-costs-per-hot-entity-file-split
title: What a read verb costs per hot entity file, split by phase and counted by a committed script, at four corpus sizes
created: 2026-12-06T11:52:22Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - bench/index-cost/**
blocked_by: []
done_criteria: |
  bench/index-cost/ holds a committed script, standard library only and never run in CI, that takes a repository path and a work directory the caller names, clones the repository there, and builds four corpora from it: as it is, and with a quarter, a half and all of the archive moved back under .ank/entities and committed. On each, with a warm index, it runs status, context, context <path>, find <word>, find --json, show <id>, log <id>, scope <path>, graph, check and review, and prints per verb: the files stat-ed and hashed from ANK_INDEX_REFRESHED, the entity files parsed and index opens from ANK_TRACE_READS, the git processes from GIT_TRACE, the read system calls and bytes read from the process's own accounting where the platform gives them, and wall milliseconds as a ratio only. It prints the same for the first verb on a deleted index. Run on this repository at a commit the log names, the task's log carries the table, the slope per hot file for each verb, and for the slope of status and of find the phase that owns it, established by counts from an instrumented build and never by reading the code: the directory walk and stats, the read of the files table, the rows a verb materialises, or something else named. The log ends with what would make a read verb's cost independent of the hot file count, each candidate with the count that supports it, and no change to crates/ is part of this task.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 2
---

The corpus grows and every verb slows with it; this is the measurement the optimisation is planned from, and nothing is changed before it.

First numbers, 2026-12-06, ank 0.9.4, one Linux machine, a lab clone, best of three, warm index. Real corpus (1042 hot files, 3267 archived) against the same corpus with the archive moved hot (4309 hot): status 87 ms to 214 ms, context 104 to 214, find 96 to 206, log 88 to 160, graph 70 to 165, check 1975 to 3535, review 2156 to 3518; first verb on a deleted index 641 ms to 2267 ms. That is about 40 microseconds per hot file on every read verb over a floor near 50 ms, and about 0.5 ms per hot file on check and review.

What is already ruled out: status and graph parse no entity file (ANK_TRACE_READS: 0 entity lines) and a warm refresh hashes none (hashed=0), so the slope is not parsing and not hashing. The read system calls of ank log rose from about 1300 to about 4560 between the two corpora, which includes SQLite's own page reads and so does not separate the walk from the queries. Archiving is the lever that exists today and it works for the default verbs, which do not walk the archive; show, log and find --all do.

Wall times are ratios here, never bounds (ADR-cc65f1388a71): the counts are the measure.
