---
id: TASK-f2bc939dad7d
type: task
slug: verbs-read-only-the-index-rows-of-the-hot-half-t
title: "Verbs read only the index rows of the hot half: the archive's rows are left out of the files table read"
created: 2026-12-20T17:45:28Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-af4c904627be]
done_criteria: |
  known_files and every read of the files table a verb makes without --all select the hot rows in the query rather than reading every row and filtering after; measured with bench/index-cost on the four corpora, the bytes and read system calls of that read stay constant as the archive grows (today about 570 KB and 144-150 reads at 4,570 rows, LOG-b16d2ad378e7), with the table before and after in the log. Through the binary, every verb answers byte for byte as before with and without --all, on a corpus whose archive holds an entity and whose hot half holds another of the same title.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/eee90e0ce5a2@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/00619b3e983d@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/e40707347516@1aa1e51
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-c42e-update-routes
  - type: test
    ref: local/40f50d9ee4ca@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/b9c17972997c@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/5649b48475f6@06297f2
    tree: scope/f2f030e7b984
    criteria: 0985aaeebd3f
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Candidate 4 of LOG-b16d2ad378e7. After the schema-ahead task because both edit index.rs.
