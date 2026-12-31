---
id: ADR-c9d2cb4aeefa
type: adr
slug: workers-run-in-numbered-slots-that-keep-their-ca
title: Workers run in numbered slots that keep their caches between tasks, and every part of it is a setting
created: 2026-12-30T19:18:34Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/src/config.rs
  - crates/ank-contract/src/verbs.rs
constraint: |
  A worker runs in a slot: a numbered worktree the runtime keeps and gives to one task at a time. Between two tasks the sources are brought to the new base and whatever git does not track is removed, except the paths slots.keep names. By default there are as many slots as workers, a slot outlives its mandate, and the caches kept are bounded in total by slots.max_size, 10 GB, the least recently used going first and never one in use. slots.mode is reuse by default, fresh for a new worktree per task, or shared to give every worker one build directory, whose cost ank states. A slot passes its number to what runs in it, and slots.env builds variables from it, so that ports, databases and caches are told apart or shared by configuration. ank names no language, build tool or cache in its code: what to keep, what to prepare and which shared cache to use are entries of the configuration, with examples in the documentation. Runs marked heavy take turns on the machine, one at a time by default. An agent commits in its own slot; what it leaves uncommitted is recorded before the slot is given again, and is never discarded. By default the verification of a batch runs in a slot no agent writes to, and uses no cache an agent can write.
ratified: b1bee5d04739
anchor: 51a04c80d86e2299342537f040d766e68148375c
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:16:27Z
schema: 4
version: 2
---

Decided with Sean on 2026-12-30. He raised that a worktree per agent can cost more in caches than it brings, and asked that users keep the choice.

## Measured on 2026-12-30 on this repository, Windows 11, one run each

| What | Cost |
|---|---|
| files of a worktree | 29 MB, 10.1 s to create |
| target/ of the main checkout, while a test build was running in it | 1607 MB, of which 908 MB incremental and 663 MB deps |

So the sources weigh little and the build directory is the cost, in disk and in the time to fill it again.

## Four ways

- **A new worktree per task.** The simplest isolation, and everything is built again each time.
- **Slots used again.** The cache stays warm and the disk is bounded by the number of slots. The danger is what a task leaves behind. The default.
- **A compiler cache common to all.** Slots share dependencies without sharing a lock. One more tool, so an option through slots.env.
- **One build directory for all.** The least disk, and Cargo locks the whole of it, so workers wait for each other. Possible, and not advised.

## Why the final verification stands apart

A cache several agents write lets one change the result of another, by accident or not. The batch is what a person trusts, so by default nothing an agent wrote reaches it, except the commits.

## Not measured yet

Whether a slot used again gives the same results as a new one, and what each way saves. The task that measures it is written with this decision.
