---
id: LOG-34a3d786f9ab
type: log
title: "Measured on PR #911 head 8f39e14b with gh api commits/<sha>/check-runs: 18 runs from 3 workflows"
created: 2026-12-20T13:24:57Z
author: claude-code/opus-5.5+task-cb04-ci-names
scope:
  - .github/workflows/install.yml
  - .github/workflows/release.yml
  - .github/workflows/docs.yml
  - .github/workflows/ci.yml
about: TASK-cb047332c915
seq: 2
schema: 4
version: 1
---

 (ci 50628673599, install 50628673653, docs 50628673493), 18 distinct names, 0 shared. Install jobs report as install / ubuntu-latest, ubuntu-24.04-arm, macos-latest, macos-15-intel, windows-latest, all 5 success. ci's macos-latest and windows-latest legs went red at the 'ank check' step on TASK-b21c42261f9c 'done_criteria diverges from the claim' -- another agent's live claim (task-b21c-specs), not this change; local ank check shows no such fault now.
