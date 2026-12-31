---
id: ADR-fd36da79a348
type: adr
slug: finished-work-is-integrated-in-batches-a-failing
title: Finished work is integrated in batches, a failing batch names its culprit, and a pull request is one view of a batch
created: 2026-12-30T18:11:01Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-contract/src/verbs.rs
  - docs/multi-agent.md
constraint: |
  ank land brings finished tasks into an integration branch, in blocked_by order, each landed commit naming its task. By default a batch closes when land.batch tasks are ready, 5, or sooner when a waiting task needs one of them, or when nothing else can run; 1 lands each task alone and 0 lands all at the end. How long a batch waits, what happens when it fails and whether a correction task is filed are settings under land: too. A verifier declared when: batch does not run at done: the task closes owing it, every surface that shows the task says so, and it runs once on the merged batch. When a batch fails, the default is to search it for the merges that make it fail, keep them out, land the rest, and file one correction task for each task kept out; rejecting the whole batch or stopping for a person are the other two. A finished task is never reopened, and a conflict is treated the same way. A verifier that fails and then passes on the same content is reported as unstable and accuses nobody. land.pull_request is mandate by default, one for the whole run, or batch, task or none; it is opened only where the publish level allows it, and its text is drawn from the corpus: tasks, criteria, proofs, what was not verified, questions. A forge is reached only by the runtime, through a command the repository configures, and no corpus verb reads one.
amends: [ADR-9412e24fb60e]
ratified: 16eeee89708e
anchor: 46c5200707de94c50fe52f20f721ca3cb83584cb
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:15:57Z
schema: 4
version: 6
---

Sean asked on 2026-12-30 to rethink merges, pull requests and CI in favour of ank, for cost and cycle time.

## Measured on this repository, 2026-12-30

- The last 100 merged pull requests took 21 min from opening to merge at the median, 56 min at the 90th percentile.
- A successful ci.yml run lasts 22.7 min at the median on a pull request (44 runs) and 26.2 min on the push that follows its merge (24 runs).
- 32 of the last 100 merges changed nothing outside .ank/.

One pull request per task therefore pays that wall for each task. A batch of ten pays it once.

## The trade-off

Batching gives up the proof that each merge alone was green. Merge queues accept the same and search the failing batch, as do Trunk, Mergify and Graphite. Each task still closed on its own light verifiers, and the search costs about log2(n) runs for one culprit.

## Review

A person can still review a pull request where a project wants one. What a reviewer needs, the criterion, the proof and what was not verified, is already in the corpus, so ank writes it once instead of an agent writing it again.

## What it changes elsewhere

ADR-9412e24fb60e says that no verb reads a forge. That stays for who may ratify and for every corpus verb; the runtime may talk to one through a configured command. "Integration is a task" in docs/multi-agent.md stays right for work done by hand, and the page gains this route. Issues #966 and #967 are this decision.

## Settings

Revised on 2026-12-30 under ADR-042465966555, before ratification: what was a rule here is now a default, and the reasons above are the reasons for the default.

## Batches of five and one pull request, chosen with Sean on 2026-12-30

Three rhythms were compared: test after each task, once at the end, or by small batches. He chose batches of five. One task at a time pays a full suite for each; all at the end finds a break when twenty tasks are mixed. A batch also closes early when a waiting task needs one of its members, so that size never holds work back.

He chose one pull request for a whole run, so that the forge's CI runs once. The cost is a larger diff to read, which its text, ordered by task, is meant to ease. Five is a judgement and was not measured.
