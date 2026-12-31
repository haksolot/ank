---
id: TASK-a41c919ae65b
type: task
slug: a-mandate-runs-across-the-members-of-a-project-a
title: A mandate runs across the members of a project, and a linked change is published only when every part is green
created: 2026-12-30T19:44:37Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/run.rs
  - crates/ank-cli/src/mandate.rs
  - crates/ank-cli/src/land.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-core/src/config.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/project_run.rs
  - docs/multi-agent.md
  - docs/peers.md
  - docs/config-keys.md
blocked_by: [TASK-3a5d3730c731, TASK-dc4245cbdf1a, TASK-f4651f429293]
done_criteria: |
  Through the binary, with a pilot, two members, a bare remote each, a stub agent and a stub forge: a mandate signed in the pilot names tasks of both members, and each worker runs in a slot of the member its task belongs to, claims and closes there; the limits on workers, memory and heavy runs count for the whole run and not per member; with a task in each member linked by blocked_by, a red verification on one side publishes neither, and both green publish in blocked_by order, one pull request per member, each naming the other; tasks outside the link are published regardless; a publication refused on the second member leaves the first as it is, says the state of each, exits non-zero, and the next call resumes without a second pull request; the setting that publishes each part alone behaves as named; a task of a repository that is no member is refused when the mandate is written.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out the second half of ADR-14b93292cf75, to be ratified first. Mirrored work (#972) is not decided.
