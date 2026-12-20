---
id: LOG-6cce4dd29c2f
type: log
title: "Windows, probe run 50660186207 alone-nextest job 156321013027 (a9c9505b, no fix): under nextest the"
created: 2026-12-20T18:16:42Z
author: claude-code/opus-5.5+task-44c2-release-windows-hang
scope:
  - .github/workflows/release.yml
  - crates/ank-cli/tests/**
  - crates/ank-daemon/src/**
  - crates/ank-cli/src/**
  - .config/nextest.toml
about: TASK-44c27a5c7d03
seq: 6
schema: 4
version: 1
---

 orphan forms too, FAIL 18.508s with 'left 1 connection(s) ... open 5s later'. So nextest never prevented the orphan; why the old test (stderr joined before the listener dropped) ended under nextest in PR 924 (15s) was not measured. With the fix, probe run 50660635673 (32b29837, fix d2b075b2): alone-cargo job 156322384392 ok 13.98s, module-cargo 156322384271 4 ok 16.26s, alone-nextest 156322384002 PASS 21.772s. release.yml's bound exercised in the same run, job 156322384299: a test step with timeout-minutes 3 running cli::concurrent_readers_of_a_cold_corpus_of_this_size_all_answer: 'The action test has timed out after 3 minutes', steps.test.outcome read as failure, and the next step printed '::error::still running when the step ended: cli::concurrent_readers_of_a_cold_corpus_of_this_size_all_answer'.
