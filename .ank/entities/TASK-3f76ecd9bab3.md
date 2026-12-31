---
id: TASK-3f76ecd9bab3
type: task
slug: a-run-ends-with-a-report-a-person-reads-in-one-p
title: A run ends with a report a person reads in one page, and a configured command is told
created: 2026-12-30T18:57:35Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/run.rs
  - crates/ank-cli/src/project.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-core/src/config.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/run_report.rs
  - docs/multi-agent.md
  - docs/config-keys.md
blocked_by: [TASK-10286b0f6836, TASK-e64d548f270b]
done_criteria: |
  Through the binary with stub agents: at the end of a run, a limit reached and a stop included, ank report prints in this order what waits for a person with its recommendation, what was integrated with the added tasks apart, what failed or is blocked with the place of the work, what was not verified with the number of nothing given, and the cost with what was not measured; the same report is found again later from the corpus and with --json; notify.command receives it on its standard input at the events notify.on names, a command that fails or hangs changes neither the run nor its exit code and is named, and no service is named in the code; with nothing configured, nothing is sent.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-a51a918f7f22 and ADR-1b741d7fa89f, to be ratified first.
