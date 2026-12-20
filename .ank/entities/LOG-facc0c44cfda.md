---
id: LOG-facc0c44cfda
type: log
title: "Scope widened to crates/ank-contract/src/verbs.rs and crates/ank-cli/tests/golden-json/help.json:"
created: 2026-12-20T13:48:12Z
author: claude-code/opus-5.5+task-024d-scope-globs
scope:
  - crates/ank-core/src/scope.rs
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/tests/cli.rs
  - crates/ank-cli/tests/peer_scope.rs
  - docs/format.md
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/golden-json/help.json
about: TASK-024d011e5c73
seq: 4
schema: 4
version: 1
---

 ank help scope prints the CommandSpec notes of verbs.rs, so the clause 'ank help scope lists the glob forms' is answered there, and help.json is its golden. All matching goes through ank_core::scope (ScopeSet, live_globs, validate_globs); new/amend normalise backslashes to / before storing, which is 'stored as today'.
