---
id: LOG-d56c7c94bd19
type: log
title: "Correction to LOG-40c2937484f7, watch: the decision that forbids a watcher answering a verb is"
created: 2026-12-20T20:12:15Z
author: claude-code/opus-5.5+task-1438-git-cost
scope:
  - bench/git-cost/**
about: TASK-14384a44d91d
seq: 6
schema: 4
version: 1
---

 ADR-24e21cb83793 ("The daemon watches what it was declared, answers no verb, and fetches nothing but refs/ank/*"), not ADR-4b45f344344f, whose constraint today is about proof records and the claims mirror. crates/ank-daemon/src/lib.rs's module doc still cites ADR-4b45f344344f for 'It answers no verb': a stale citation, outside this task's scope, reported and not fixed.
