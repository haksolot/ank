---
id: LOG-f608ea7bb059
type: log
title: "PR #896 run 50508821211, ci / windows-latest job 155848340405, image windows-2025-vs2026"
created: 2026-12-19T16:25:24Z
author: ZeDKouill3@claude
scope:
  - .github/workflows/ci.yml
  - .github/workflows/release.yml
about: TASK-98ee69819055
seq: 3
schema: 4
version: 1
---

 20261213.340.1 (the one without unzip): the mise step printed 'mise-v2026.10.17-windows-x64.zip: sha256 32bcfda5f72bf7cb189e18ba93c2798bffcb4a678fd004e3127780363f2d8c8c, as pinned' then, from the Expand-Archive extraction, mise --version '2026.10.17 windows-x64 (2026-10-21)'; mise install --locked gave 'cargo-nextest 0.9.148'; cargo fmt --check and clippy passed; nextest 'Summary [985.556s] 1824 tests run: 1824 passed (1 slow), 0 skipped'; job conclusion success. Every other ci, install and docs job of the run passed or skipped as on main.
