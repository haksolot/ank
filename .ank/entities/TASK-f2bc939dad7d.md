---
id: TASK-f2bc939dad7d
type: task
slug: verbs-read-only-the-index-rows-of-the-hot-half-t
title: "Verbs read only the index rows of the hot half: the archive's rows are left out of the files table read"
created: 2026-12-20T17:45:28Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-af4c904627be]
done_criteria: |
  known_files and every read of the files table a verb makes without --all select the hot rows in the query rather than reading every row and filtering after; measured with bench/index-cost on the four corpora, the bytes and read system calls of that read stay constant as the archive grows (today about 570 KB and 144-150 reads at 4,570 rows, LOG-b16d2ad378e7), with the table before and after in the log. Through the binary, every verb answers byte for byte as before with and without --all, on a corpus whose archive holds an entity and whose hot half holds another of the same title.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
schema: 4
version: 2
---

Candidate 4 of LOG-b16d2ad378e7. After the schema-ahead task because both edit index.rs.
