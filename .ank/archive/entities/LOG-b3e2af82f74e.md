---
id: LOG-b3e2af82f74e
type: log
title: "Reproduced through the binary (unfixed build, corpus: one identity, three live claims, claimed"
created: 2026-12-20T22:06:05Z
author: claude-code/opus-5.5+task-7ba9-held-in
scope:
  - crates/ank-cli/src/context.rs
  - crates/ank-cli/tests/**
about: TASK-7ba906a7e482
seq: 1
schema: 4
version: 1
---

 stamps forged lowest=:01, mid=:03, highest=:03, so taken-last with ties by lowest id = mid id). 20 runs each: context 3 distinct outputs, held 9/6/5 over the three ids; find 3 distinct, marker 8/9/3; scope 3 distinct, marker 8/6/6; status 1 distinct, names the LOWEST id 20/20; log (no id) acts on the lowest id 20/20. Two rules, both wrong: context::held_in takes the first Claimed entry of a HashMap (random per process seed), claim::on_task takes the first live ref in for-each-ref order (lowest refname). Neither picks the claim taken last. Regression test cli.rs several_claims_under_one_identity_name_the_last_one_taken_on_every_run red: context printed f02 then f01 on run 2.
