---
id: TASK-88766a1f4bca
type: task
slug: the-bench-compares-agents-with-the-skill-without
title: The bench compares agents with the skill, without it, and with ank teaching itself
created: 2026-12-30T19:18:25Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - bench/**
blocked_by: [TASK-69741b6d01fe, TASK-bd4ae6710701, TASK-32ed017895bd]
done_criteria: |
  bench/ holds a committed family of scenarios, orient, work one task, meet a refusal, hand back, and plan a slice, run in three arms: the installed stub, no skill at all, and the self-teaching binary; at least 15 runs per arm and scenario, with the model and its version named; the table gives success, tokens, commands that failed and commands that do not exist, each with its spread; failures are read and classed; and the log states what the numbers allow on withdrawing the skills. If they do, a proposed decision superseding ADR-cfc74e53a744, ADR-e1d750884b82 and ADR-a8f9c603a0e7 and the task of its sweep are written with it; if not, what was missed becomes tasks. The number of runs and an estimate of tokens are given to Sean before the campaign starts.
criteria_by: creator
schema: 4
version: 1
---

Carries out the measure ADR-1a1c562b202d asks for before skills are withdrawn. ADR-9e7cf2255bb7 governs the bench.
