---
id: TASK-c691e5df3f97
type: task
slug: ank-run-sandbox-and-ank-sandbox-run-a-command-in
title: ank run --sandbox and ank sandbox run a command in the entry named, after a probe that shows it isolates
created: 2026-12-30T18:28:57Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/src/sandbox.rs
  - crates/ank-cli/src/run.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-core/src/config.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/sandbox.rs
  - docs/multi-agent.md
  - docs/config-keys.md
blocked_by: [TASK-8182a464d84a, TASK-6524f1cbb163]
done_criteria: |
  Through the binary: ank sandbox <name> -- <command> returns the command's own exit code; ank run --sandbox <name> starts the stub agent through that entry, --no-sandbox without, and with neither sandbox.default decides, all three shown; an unknown name is refused before any worktree exists; an entry whose command isolates nothing is refused by the probe, naming each limit that did not hold, and one that isolates passes, on Linux in CI with a real tool; the probe runs once and again when the entry changes, counted; the network list takes an added host without a rebuild, and a refused host is in the report; a verifier the runtime runs for a sandboxed worker runs in the same entry; ank status and --json name the sandbox or say none; a user's own entry overrides a shipped one, and no tool is named under crates/*/src outside the shipped entries, checked by a test.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-21880173d2b3, to be ratified first.
