---
id: TASK-d39a2c4abd6f
type: task
slug: amend-criteria-and-new-adr-constraint-keep-the-i
title: amend --criteria and new adr --constraint keep the indent of a criterion's first line
created: 2026-12-20T10:22:48Z
author: claude-code/opus-5.5+task-6a81-field-roundtrip
status: done
scope:
  - crates/ank-cli/src/human.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/tests/writes.rs
blocked_by: []
done_criteria: |
  Through the binary, ank amend <id> --criteria and ank new adr --constraint given a multi-line value whose first line opens on spaces or a tab store that first line with its indentation, as ank new task --criteria and ank claim --criteria already do: ank show --json returns the value with only its trailing whitespace normalised to one final newline, and ank check reports no non-canonical form afterwards. A value that is blank is refused as it is today.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/4d2e942ab8cd@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/562914106ec8@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/763c3da39050@d29b061
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
    reused: local
    by: claude-code/opus-5.5+task-8d3c-touch-rehash
  - type: test
    ref: local/2a7df1f4a251@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/99ad4ebe2f4b@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/77a4b7e6a875@8adafaa
    tree: scope/639ff4b219aa
    criteria: bd5caa31120b
    verifier: test-ank-cli@f3a5da7d2d74
    via: verifier
schema: 4
version: 3
---

Measured on TASK-6a817eb72301 (2026-12-20): amend --criteria runs claim::ensure_trailing_newline(c.trim()) (crates/ank-cli/src/human.rs, the --criteria arm of amend) and new adr --constraint goes through required(), which returns v.trim() (crates/ank-cli/src/commands.rs). Both strip the leading indentation of the first line, so '  indented\nsecond' is stored as 'indented\nsecond\n': an indented criterion or a code sample loses its shape, while new task --criteria (ensure_newline: trim_end only) and claim --criteria keep it. The emitter now writes such a value with |2 (TASK-6a817eb72301), so keeping the indent no longer breaks the YAML. Not fixed there: human.rs was being edited by another worker, and the fix changes the verbs, not the writer.
