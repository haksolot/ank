---
id: ADR-1b741d7fa89f
type: adr
slug: unattended-work-runs-under-a-mandate-a-person-si
title: "Unattended work runs under a mandate a person signed: tasks, a perimeter and limits, inside which an orchestrator decides"
created: 2026-12-30T18:10:57Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
constraint: |
  By default the runtime launches a task without a person present only under a mandate: a signed tag object at refs/ank/mandate/<id> naming tasks by id and criterion hash, the perimeter other work may touch, and the limits it sets apart from the configured ones. A worker reports what it finds and starts nothing. The orchestrator, an agent the runtime runs under an identity of its own, decides what follows: with autonomy.discovered at orchestrator, the default, it may write and launch tasks inside the perimeter and the limits, each recorded as added, by whom, from which finding and why; corrections allows only those of a failed batch, and none allows nothing. The identity that wrote the criterion of an added task does not execute it. Without a running orchestrator, corrections applies. A task whose criterion changed since the signature is out. autonomy.mandate: off, a person's choice, lets any ready task run within the configured limits. No agent signs or widens a mandate, and the runtime ratifies nothing. A limit reached stops what exceeds it and says so. publish, local by default, governs branches of code alone. A question for a person waits, blocks only what depends on it, and is never settled by silence. A run ends with a report.
ratified: dfbd6ff7fc8e
anchor: e554085d9f1307be48eaffbdeecf2cf0ec84ec4d
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:15:32Z
schema: 4
version: 6
---

Decided with Sean on 2026-12-30: the person approves a closed list of tasks before the night, and the runtime starts nothing else.

## Why a signed object

Autonomy moves the control from each act to the plan. The approval must therefore be as solid as a ratification: held in a ref, signed by a person, and tied to the criteria as they were read. It takes the form of ADR-5e47007a75be, with another subject.

## Publish levels

- local: merges into a local integration branch, and the person pushes. The default.
- push: pushes that branch.
- pr: opens the pull request of the batch.
- merge: merges it once the required checks are green.

A repository or a person who wants more autonomy signs for it, mandate by mandate.

## refs/ank/* are apart, and it has to be said

A claim or a ratification reaches origin as soon as it is written (#892). A sentence such as "nothing is pushed" would be false, which is why the constraint speaks of branches of code.

## Attended work

ank run <task> typed by a person needs no mandate: the person is there.

## Not decided here

The form of a question and its answer (#970) and of a worker's report (#969).

## Settings

Revised on 2026-12-30 under ADR-042465966555, before ratification. Working without a mandate becomes possible, as a person's explicit choice for a repository. Two points stay fixed and are put to Sean as such: an agent does not sign a mandate, and the runtime ratifies nothing. Without them the record would no longer say who decided.

## What Sean chose on discovered work, 2026-12-30

Three routes were put to him: note it and stop there, launch only the corrections of a failed batch, or launch whatever stays in the same perimeter. He prefers autonomy, with a precision that settles the weak point of the third: a worker does not decide. It reports to the orchestrator, which takes the measures.

So the worker that meets a problem does not write its own next task and criterion, and the person bounds the whole by a perimeter and limits rather than by a closed list alone. An added task is always told apart from an approved one, in the corpus and in the report.

What the orchestrator cannot do is what would remove the bound: sign, widen, ratify, or close a task without its verifiers.

## Default limits

Each is a setting, and a mandate may set its own.

| Limit | Default |
|---|---|
| workers at once | 2 |
| free memory and disk needed to launch one | 2 GB and 5 GB |
| duration of one attempt, waiting for a turn not counted | 2 h |
| silence before the orchestrator is told, the worker left running | 20 min |
| attempts per task, the next one reading the log of the one before | 2 |
| failures in a row before everything stops | 3 |
| tasks the orchestrator may add | 10 |
| whole run | 10 h |
| time to start after the signature | 24 h |
| tokens | no ceiling; shown when the agent command reports them |

They were proposed to Sean on 2026-12-30, who did not object to them, and were not measured under a real run. One indication: on 28 tasks of this repository, matched by their claim and done commits since October, the time between the two was 11 min at the median, 40 min at the 90th percentile and 54 min at most. His other projects have single suites of 40 min.

An agent that says its quota is spent waits for the reset, and that is no attempt.
