---
id: LOG-b76fa4a26e18
type: log
title: "Emitter fixed in parse.rs (quote+escape controls, U+2028/2029/FEFF, tab before # / after :,"
created: 2026-12-20T10:20:19Z
author: claude-code/opus-5.5+task-6a81-field-roundtrip
scope:
  - crates/ank-core/src/parse.rs
  - crates/ank-core/src/log.rs
  - crates/ank-cli/tests/writes.rs
  - crates/ank-cli/tests/cli.rs
about: TASK-6a817eb72301
seq: 2
schema: 4
version: 1
---

 leading/trailing tab, Null/NULL/True/FALSE...; block |2 when the first non-empty line opens on space/tab, |+ for 2+ trailing newlines or all-newline values; BOM read past in parse_entity); log.rs refuses Zl/Zp. ank-core unit round-trip green on 18 one-line and 13 block values. Binary tests: author Null and BOM now green; 4 still red, NOT on the YAML: the verbs normalise before writing. Measured: new --title/--scope and log trim surrounding whitespace ('\tleading' -> 'leading'); new adr --constraint and amend --criteria trim then append one newline ('  ind\nx' -> 'ind\nx\n', 'a\n\n' -> 'a\n'); new --criteria appends a newline. A literal 'byte for byte as given' is then false even for criteria 'ok' (-> 'ok\n'). Asked orchestrator which reading to take.
