---
id: TASK-abb48ad1c4c7
type: task
slug: hooks-status-names-an-installed-command-whose-bi
title: "hooks status names an installed command whose binary path the harness shell cannot run, and the cause of #854 on 0.9.5 is measured"
created: 2026-12-10T05:51:12Z
author: haksolot@vmi3223161
status: done
scope:
  - crates/ank-cli/src/hooks.rs
  - crates/ank-cli/tests/hooks_status.rs
  - crates/ank-cli/tests/hooks_install.rs
blocked_by: []
done_criteria: |
  The task's log records, measured on a Windows runner with ank installed by npm install -g, what path ank hooks install claude writes at the current commit and whether a settings file written by an earlier version is rewritten by a second install; through the binary on all three platforms, ank hooks status given a settings file whose ank command carries a verbatim \\?\ path reports that entry as one the harness shell cannot run and names ank hooks install claude, and ank hooks install claude replaces it with the form TASK-021d53d80c1d pinned.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
proof:
  - type: test
    ref: local/e3b0c44298fc@56062a7
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/6c2838c1ea08@8b58302
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-core@835b758e7ce5
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-bc77-find-fields
  - type: test
    ref: local/d9525f1d7fff@602e4d3
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-contract@0af4f641583a
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-62a6-reject-write
  - type: test
    ref: local/4a40cdf20b3b@602e4d3
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-62a6-reject-write
  - type: test
    ref: local/cde2711b0c0e@56062a7
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/4af209929a00@56062a7
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/237d26877632@56062a7
    tree: scope/1caff9a5bd1b
    criteria: fe5c0338bebb
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Issue #854 was filed on 2026-11-24 against 0.9.5 (b428426), and the fix for the verbatim path, TASK-021d53d80c1d at ff25eecb, is an ancestor of the v0.9.5 tag. So either the settings file was written by an earlier version and never rewritten, or the fix misses the path an npm global install resolves to. With the hook failing, the pre-tool-use guard fails open and guard.corpus and guard.edit are not enforced on Windows.
