---
id: TASK-e2bc8b2b2c03
type: task
slug: the-workspace-drops-the-terminal-reader-no-verb
title: "The workspace drops the terminal reader: no verb tui, no crate ank-tui, no terminal library in the lockfile"
created: 2026-12-06T11:52:22Z
author: haksolot@vmi3223161
status: in_progress
scope:
  - Cargo.toml
  - Cargo.lock
  - crates/**
  - docs/**
  - .config/nextest.toml
  - skill/**
  - README.md
  - .github/workflows/**
  - .ank/config.yml
  - .ank/entities/SPEC-734add150ae2.md
blocked_by: [TASK-4f3e1a9890cd]
done_criteria: |
  crates/ank-tui is gone, the workspace members and ank-cli's dependencies no longer name it, ank-contract declares no verb tui and ank tui is refused like any unknown verb, with ank help, ank help --json and its golden agreeing. Cargo.lock holds no ratatui, crossterm or mio, and the task's log gives the lockfile entry count before and after. crates/ank-cli/tests/tui.rs and every fixture, nextest override, environment variable, event and documentation page that existed only for the reader are removed; what the watcher and the event stream serve to any client stays. No tracked file outside .ank/ cites ADR-8bd76e8d7c4e, ADR-ac6be1ebe9aa or ADR-c015c0526fc0, in full or shortened; ADR-f0665c68d03d no longer scopes a path that is gone; docs/integrating.md says that the terminal reader lives in haksolot/lazyank and rests on --json and the event stream ank watch serves, as ADR-b472abab1abd states. ank check reports no dead scope and no stale citation caused by the removal, and the log carries, from one CI run on a pull request before and one after, the summed test seconds and the job time per platform.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
schema: 4
version: 7
---

Blocked by the citation sweep because both rewrite the same files. Not blocked by the export any more: on 2026-12-06 the maintainer chose to remove the crate with no destination repository yet, the history staying in git for a later export (TASK-63f37dd50b20). The removal itself is decided by ADR-b472abab1abd, ADR-eae4a2a41862 having been narrowed to recall alone. ADR-b472abab1abd, ADR-d29ef361bf77 and ADR-4171e29eb4ff are the successors the remaining citations are re-pointed to or dropped for. Expect macOS to lose about a third of its summed test time and Windows about 1%: the wall is set by Windows and does not move with this.
