---
id: LOG-d9d1d05b98bb
type: log
title: "Measured ank check after removing crates/ank-tui: with the deletion only staged, exit 8 with 178"
created: 2026-12-21T00:37:38Z
author: claude-code/opus-5.5+task-e2bc-drop-tui
scope:
  - Cargo.toml
  - Cargo.lock
  - crates/**
  - docs/**
  - .config/nextest.toml
  - skill/**
  - README.md
  - .github/workflows/**
  - .ank/config.yml
about: TASK-e2bc8b2b2c03
seq: 7
schema: 4
version: 1
---

 dead-scope faults on 91 done tasks; once committed (fcc8692a), exit 0 and 0 faults: ADR-3094538d831e lowers a scope git records as deleted. ADR-f0665c68d03d's entry crates/ank-tui/src/paint.rs then yields no finding at all, neither fault nor signal (grep of check --all), so it cannot turn CI red before Sean's reanchor. Remaining removal-related signals: 3 enforced_by entries of ADR-8bd76e8d7c4e naming deleted tests (go with its supersession by ADR-b472abab1abd), TASK-63f37dd50b20 closed with scope crates/ank-tui/** (owes nothing). Lockfile after: 50 [[package]] entries (201 before), no ratatui, crossterm or mio. help --json golden: only the tui verb leaves, every other verb byte-identical.
