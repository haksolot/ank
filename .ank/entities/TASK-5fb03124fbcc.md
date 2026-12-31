---
id: TASK-5fb03124fbcc
type: task
slug: what-reused-slots-new-worktrees-and-a-shared-com
title: What reused slots, new worktrees and a shared compiler cache cost, and whether a reused slot gives the results of a new one
created: 2026-12-30T19:18:36Z
author: claude-code/opus-5.6+plan
status: open
scope:
  - bench/worktree-cost/**
blocked_by: []
done_criteria: |
  bench/worktree-cost/ holds a committed script that plays the same sequence of real commits of this repository in a new worktree each time, in a reused slot, in slots with a compiler cache, and with one shared build directory, with one and with two workers at once; it reports time, disk, peak memory and time spent waiting on a lock, with the number of runs and the spread, on Windows and on Linux; the verdict of each verifier is compared between a reused slot and a new worktree, on commits that remove a file, change a dependency and change a build script, and any difference is explained; the log states the figures and what they change in the defaults of ADR-c9d2cb4aeefa, before it is ratified.
criteria_by: creator
schema: 4
version: 1
---

Provides the figures ADR-c9d2cb4aeefa lacks. Heavy: on Sean's laptop one run at a time, with 2 GB of memory free, and the compiler cache is installed for the measure only.
