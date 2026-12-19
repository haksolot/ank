---
id: LOG-fa2e71f488c0
type: log
title: "Cause, read from job logs: windows-latest image windows-2025-vs2026 20261129.326.1 (main run"
created: 2026-12-19T16:04:45Z
author: ZeDKouill3@claude
scope:
  - .github/workflows/ci.yml
  - .github/workflows/release.yml
about: TASK-98ee69819055
seq: 1
schema: 4
version: 1
---

 48497295763, green, 2026-12-10) ran unzip; 20261213.340.1 (PR #895 run 50506702694, job 155841831705) printed 'mise-v2026.10.17-windows-x64.zip: sha256 32bcfda5..., as pinned' then 'line 34: unzip: command not found', exit 127. The PR's diff touched no workflow. docs.yml carries the same unzip line but its build job runs on ubuntu-latest only, so its zip branch never runs and is left as is.
