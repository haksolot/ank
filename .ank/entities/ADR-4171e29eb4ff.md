---
id: ADR-4171e29eb4ff
type: adr
slug: a-reader-draws-the-blocked-by-graph-as-it-sees-f
title: A reader draws the blocked_by graph as it sees fit, and ank graph is the only rendering kept here
created: 2026-12-06T11:49:15Z
author: haksolot@vmi3223161
status: proposed
scope:
  - docs/integrating.md
constraint: |
  This corpus holds no rule about how a reader draws the blocked_by graph: ank graph prints it as text, and any other drawing is decided in the reader's own repository.
supersedes: ADR-c015c0526fc0
schema: 4
version: 1
---

Retires ADR-c015c0526fc0, whose whole scope is crates/ank-tui and leaves with the crate. The text of that decision travels with the reader's history.
