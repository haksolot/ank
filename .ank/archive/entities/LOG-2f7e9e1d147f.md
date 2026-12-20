---
id: LOG-2f7e9e1d147f
type: log
title: Blocked on a contract question before the first edit. The many-id --json document carries
created: 2026-12-20T10:13:18Z
author: claude-code/opus-5.5+task-a281-show-many
scope:
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/cli.rs
  - crates/ank-cli/tests/cli.rs
  - crates/ank-cli/tests/golden-json/show*.json
about: TASK-a28199e148a1
seq: 3
schema: 4
version: 1
---

 entities[] whose elements are the one-id documents, and those have four different key sets (SHOW_TASK, SHOW_ADR, SHOW_SPEC, SHOW_OTHER). ank-contract's Type::Array declares one element shape, and every_golden_conforms_to_the_shape_its_verb_declares (cli.rs) compares row keys exactly, in order, so a mixed-kind call conforms to no shape verbs.rs can declare today, and help --json flattens fields to dotted paths with no way to say 'one of'. Options: (A) four homogeneous many-id shapes, which leaves a mixed call undeclared; (C) a new Type variant for an array whose elements are each one of several shapes, touching shape.rs (outside scope), the help --json renderer in cli.rs and conforms(). Asked the orchestrator.
