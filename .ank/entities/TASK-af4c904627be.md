---
id: TASK-af4c904627be
type: task
slug: no-read-verb-reads-every-hot-entity-file-at-star
title: "No read verb reads every hot entity file at startup: the schema-ahead warning is answered from the index"
created: 2026-12-20T17:45:26Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/src/repo.rs
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-2e2a2d0f1f97]
done_criteria: |
  Measured with bench/index-cost (TASK-2e2a2d0f1f97) on a warm index, the read system calls of status, context, find <word>, show <id>, log <id>, scope <path> and graph no longer grow with the number of hot entity files: on the four corpora that script builds, each verb's count stays within the same constant at every size, where today it grows by about one read and 900 bytes per hot file (LOG-bd46ac8e61f9), and the table before and after is in the task's log. Through the binary: a hot file whose schema is above the one the binary reads still makes every verb print the schema-ahead warning on stderr, when the file was there at the last refresh and when it was written after it, with a cold index and with a warm one; --quiet still silences it, --json output stays byte for byte what it was, and the warning names the same files as before. If the index schema changes, an index left by the previous binary is rebuilt, tested through the binary.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@f9c6bef
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/22dc473091cf@66be396
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-2e2a-index-cost
  - type: test
    ref: local/c9059fd8109a@66be396
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-2e2a-index-cost
  - type: test
    ref: local/10d2364df640@66be396
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-2e2a-index-cost
  - type: test
    ref: local/83a23145474b@f9c6bef
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/e3f3508b4190@f9c6bef
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/4a2485b89b13@f9c6bef
    tree: scope/627fc6539b85
    criteria: 19d501b628e8
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Candidate 1 of TASK-2e2a2d0f1f97's log (LOG-b16d2ad378e7), the largest lever on Sean's priority: reading one named entity should not cost a read per entity. The stat walk stays; that is a separate task.
