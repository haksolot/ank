---
id: TASK-c897b792b2aa
type: task
slug: bench-runs-on-the-default-branch-only-and-instal
title: bench runs on the default branch only, and install skips a pull request that changes only .ank/ entity files
created: 2026-12-21T09:04:00Z
author: haksolot@vmi3223161
status: done
scope:
  - .github/workflows/ci.yml
  - .github/workflows/install.yml
  - docs/ci.md
  - docs/ci-jobs.md
blocked_by: []
done_criteria: |
  In ci.yml the bench job no longer runs on pull_request and still runs on every push to the default branch; install.yml no longer runs on a pull request whose changes are all under .ank/, and still runs on every other pull request and on the default branch. Before the change, the log names which required status checks of the main ruleset each workflow's jobs satisfy (gh api repos/haksolot/ank/rules/branches/main), and shows that neither change leaves a required check unreported on a pull request, code or corpus-only. Measured on two pull requests, one changing code and one changing only an .ank/ entity file: the jobs that ran and their wall times, quoted from gh, against PR 918 and PR 853 as TASK-b62d97ef4643 recorded them; both PRs mergeable. docs/ci.md says where bench now runs and where its red would show. No ruleset is edited.
criteria_by: creator
proof:
  - type: commit
    ref: e5e3d9f83d210e876e44d602b2f123988c756d35
    criteria: a047a83d56b7
    via: submitted
schema: 4
version: 4
---

Sean chose (2026-12-21) the proposal of TASK-b62d97ef4643 (LOG-193c978d4862): bench to the default branch (-82 s every PR, never failed), install filtered by paths for corpus-only PRs. The Windows and macOS test legs stay on pull requests. Required contexts today: ubuntu-latest, macos-latest, windows-latest, version check / ubuntu-latest, msrv / ubuntu-latest, msrv is tight / ubuntu-latest; install's legs may carry the same names as ci's test legs, which is why the criterion asks which job satisfies which context before anything moves. A workflow filtered by paths reports nothing, so a required check it alone satisfied would hold every corpus-only PR forever (merge waits for checks).
