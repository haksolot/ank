---
id: LOG-7ae60e6050cf
type: log
title: "Measured locally from Git Bash (Windows 11, powershell.exe 5.1): the *.zip branch of the mise step,"
created: 2026-12-19T16:04:48Z
author: ZeDKouill3@claude
scope:
  - .github/workflows/ci.yml
  - .github/workflows/release.yml
about: TASK-98ee69819055
seq: 2
schema: 4
version: 1
---

 cut from ci.yml with awk and run by eval, on the pinned archive (sha256 32bcfda5f72bf7cb189e18ba93c2798bffcb4a678fd004e3127780363f2d8c8c) with dir a Windows path containing a space: Expand-Archive exit 0, GITHUB_PATH gets '<dir>\mise\bin', and mise.exe from it prints '2026.10.17 windows-x64 (2026-10-21)'. A truncated archive and a missing one each make powershell.exe exit 1, so bash -e stops the step. release.yml's zip branch is byte-identical to ci.yml's for these lines. Script: tests/check-ci-zip-block.sh in the local workspace, not shipped.
