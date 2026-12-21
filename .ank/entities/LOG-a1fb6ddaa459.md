---
id: LOG-a1fb6ddaa459
type: log
title: Required checks, read before any change with gh api repos/haksolot/ank/rules/branches/main
created: 2026-12-21T09:12:27Z
author: claude-code/opus-5.5+task-c897-ci-moves
scope:
  - .github/workflows/ci.yml
  - .github/workflows/install.yml
  - docs/ci.md
about: TASK-c897b792b2aa
seq: 1
schema: 4
version: 1
---

 (2026-12-21): ruleset 21749725 'required_status_checks' lists six contexts, ubuntu-latest, macos-latest, windows-latest, version check / ubuntu-latest, msrv / ubuntu-latest, msrv is tight / ubuntu-latest (strict off); no classic branch protection (branches/main/protection 404). Which job satisfies each, read off gh pr checks 918 --json name,workflow: all six are ci.yml jobs (test matrix legs ubuntu-latest, macos-latest, windows-latest; version-check; msrv's ubuntu leg; msrv-tight). install.yml reports only 'install / <os>' (ubuntu-latest, ubuntu-24.04-arm, macos-latest, macos-15-intel, windows-latest): the prefix keeps its contexts distinct from ci's test legs, so none of the six is install's. bench reports 'bench / ubuntu-latest', not required. So: dropping bench from pull_request removes no required context (the six stay in ci.yml, untouched, on every PR); a paths-ignore on install.yml's pull_request trigger leaves an install context unreported on a corpus-only PR, and none of those is required, so neither change holds a PR, code or corpus-only. ADR-e1d7 cites install.yml#install-unix as an enforcer: the job keeps its id and runs on every PR touching anything outside .ank/.
