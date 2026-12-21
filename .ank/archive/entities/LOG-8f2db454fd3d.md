---
id: LOG-8f2db454fd3d
type: log
title: Measured after the change, 2026-12-21, read with gh run view --json jobs (queue = job startedAt
created: 2026-12-21T09:43:52Z
author: claude-code/opus-5.5+task-c897-ci-moves
scope:
  - .github/workflows/ci.yml
  - .github/workflows/install.yml
  - docs/ci.md
  - docs/ci-jobs.md
about: TASK-c897b792b2aa
seq: 4
schema: 4
version: 1
---

 minus run createdAt, run = completedAt minus startedAt, wall = run creation to last job end), same method as LOG-f1c03619c4c8 and LOG-b420e519a53f. CODE PR #959 (head 9cce44da, ci.yml, install.yml, docs/ci.md, docs/ci-jobs.md): ci run 50768287975 success, wall 1390 s. windows-latest 33/1357 (ends 1390, the path), macos-latest 33/762 (ends 795), ubuntu-latest 36/224 (ends 260), msrv / windows 33/39, msrv / macos 33/34, msrv / ubuntu 37/25, msrv is tight 36/23, version check 38/5, what changed 24/6; bench / ubuntu-latest SKIPPED, attest skipped. Against PR 918 (run 50639656672, wall 1435 s, windows ending at 1353 s, then bench 75 s ending at 1435 s): the run now ends when the slowest test leg ends; bench's tail is gone (here windows itself ran 1357 s against 1336 s, so the wall moved 1435 to 1390 s). install run 50768288127: ubuntu 7/51, arm 5/50, windows 3/93, macos-15-intel 3/169, macos-latest first cancelled at 901 s with annotation 'The job was not acquired by Runner of type hosted even after multiple attempts' (macOS arm64 capacity, no step ran), rerun with --failed: success in 78 s. docs run 50768288031: build 6/13. CORPUS-ONLY PR #960 (one new .ank/ LOG file over task/c897-ci-moves, head 28298e9f): ci run 50767933811 success, wall 319 s. ubuntu-latest 33/286 (ends 319, the path), windows 25/4, macos 58/4, msrv / ubuntu 33/5, msrv / macos 78/5, msrv / windows 24/3, what changed 11/7; version check and msrv is tight skipped by their job if, bench SKIPPED, attest skipped. install: no run at all (gh run list --branch probe/c897-corpus-only lists ci and docs only; gh pr checks 960 lists no install row). docs 50767933854 success. Against PR 853 (wall 428 s: ubuntu ending at 349 s, then bench 76 s; install's five legs 144 s): bench's 79 s tail and install's five runners are gone. Required contexts: on both PRs all six reported (ubuntu-latest, macos-latest, windows-latest, msrv / ubuntu-latest success; version check and msrv is tight success on #959, skipped-as-success on #960). gh pr view: #959 mergeable MERGEABLE / CLEAN, #960 MERGEABLE / CLEAN (its base is task/c897-ci-moves, which the main ruleset does not govern, so for the corpus-only case the evidence for main is the six contexts reporting, not the ruleset's verdict). No ruleset was edited.
