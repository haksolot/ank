---
id: TASK-dc4245cbdf1a
type: task
slug: a-run-opens-one-pull-request-whose-text-comes-fr
title: A run opens one pull request whose text comes from the corpus, through a command the repository configures
created: 2026-12-30T19:18:51Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - crates/ank-cli/src/land.rs
  - crates/ank-cli/src/forge.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-core/src/config.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/pull_request.rs
  - docs/multi-agent.md
  - docs/config-keys.md
blocked_by: [TASK-f298c6439b6f, TASK-e64d548f270b, TASK-66c132784565]
done_criteria: |
  Through the binary with a stub forge command and a bare remote: at the publish level pr, a run of three batches opens one pull request at its end, and batch, task and none behave as named; at the levels local and push the command is never called, counted; the text lists by task the title, criterion, proofs and what was not verified, then the questions and the tasks kept out, and is drawn from the corpus alone; an entry reported by an agent is quoted as such; run again, it updates the same pull request instead of opening a second; a command that fails leaves the branches as they were, names the output and is retried by the next call; no branch is forced; merge is asked of the forge only at the publish level merge; no forge is named under crates/*/src, checked by a test, and the documentation gives the entry for GitHub and for GitLab.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-cli]
method: tdd
schema: 4
version: 1
---

Carries out ADR-fd36da79a348, to be ratified first.
