---
id: TASK-abb48ad1c4c7
type: task
slug: hooks-status-names-an-installed-command-whose-bi
title: "hooks status names an installed command whose binary path the harness shell cannot run, and the cause of #854 on 0.9.5 is measured"
created: 2026-12-10T05:51:12Z
author: haksolot@vmi3223161
status: in_progress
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
schema: 4
version: 2
---

Issue #854 was filed on 2026-11-24 against 0.9.5 (b428426), and the fix for the verbatim path, TASK-021d53d80c1d at ff25eecb, is an ancestor of the v0.9.5 tag. So either the settings file was written by an earlier version and never rewritten, or the fix misses the path an npm global install resolves to. With the hook failing, the pre-tool-use guard fails open and guard.corpus and guard.edit are not enforced on Windows.
