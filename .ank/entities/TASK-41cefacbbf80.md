---
id: TASK-41cefacbbf80
type: task
slug: ank-update-under-scoop-succeeds-on-windows-while
title: ank update under Scoop succeeds on Windows while the ank.exe scoop placed is the process running it
created: 2026-12-20T19:31:37Z
author: haksolot@vmi3223161
status: open
scope:
  - crates/ank-cli/src/update.rs
  - crates/ank-cli/tests/update.rs
  - docs/install.md
blocked_by: [TASK-c42e2480ebb7, TASK-733b9c3b636a]
done_criteria: |
  On a windows-latest runner with the real scoop, ank installed from this repository's bucket at a release older than the latest (a manifest pinned to it), ank update run from that ank.exe ends with scoop holding the latest release under apps/ank/current and ank --version naming it, and exits 0; the run id and scoop's own output are quoted in the task's log. If scoop refuses because the running ank.exe is under its app directory, update hands the upgrade to a process that outlives it and the same run shows the upgrade complete; that hand-off, if added, is covered by a test through the binary on every platform's CI and changes nothing on the Homebrew or installer routes. The temporary probe workflow is gone before the close.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: diagnose
schema: 4
version: 1
---

w-c42e (TASK-c42e2480ebb7) flagged it, unmeasured: scoop update checks for running processes whose path is under the app's directory and refuses while one runs, and here the process asking is ank.exe itself. Linux stubs cannot answer it; only a Windows runner with real scoop can. Probe workflow as usual: a draft PR, gated on head_ref, removed before done.
