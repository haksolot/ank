---
id: LOG-19c3ddea0446
type: log
title: "Red through the binary (writes.rs, 6 new tests, each red before any code): new --title with a lone"
created: 2026-12-20T10:17:54Z
author: claude-code/opus-5.5+task-6a81-field-roundtrip
scope:
  - crates/ank-core/src/parse.rs
  - crates/ank-core/src/log.rs
  - crates/ank-cli/tests/writes.rs
  - crates/ank-cli/tests/cli.rs
about: TASK-6a817eb72301
seq: 1
schema: 4
version: 1
---

 CR and new --criteria '  indented\nsecond' leave invalid YAML that show refuses; log with U+2028 writes a LOG file show cannot read (log's guard passes Zl/Zp); ANK_AGENT=Null reads back as no author; amend --criteria with an indented first line reads back otherwise; a BOM file is refused as 'missing frontmatter'. show --json content is read by serde_yaml directly, not ank's reader.
