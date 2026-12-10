---
id: ADR-20e2bae3bd8c
type: adr
slug: check-peers-confronts-a-peer-s-rule-with-its-rat
title: check --peers confronts a peer's rule with its ratification ref and a peer scope with the peer's tree
created: 2026-12-10T05:59:23Z
author: haksolot@vmi3223161
status: accepted
scope:
  - crates/ank-cli/src/repo.rs
  - docs/peers.md
constraint: |
  check --peers, reading each declared peer at its default branch and through git only, reports as a signal each peer constraint binding this repository whose ratification ref is absent from the peer or does not point at its anchor, and each scope entry <peer>:<glob> of this corpus that matches no path of that peer's tree, naming the peer and the commit read; such a constraint binds as before, and check.severity may raise either kind to a fault.
amends: [ADR-a1de673043b4]
ratified: f4f47498dfc5
anchor: 993e4ef7107347e32e2b27beef833a95f7a86c8c
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-10T07:13:47Z
schema: 4
version: 2
---

Issues #859 and #861. Measured by the reporter on 0.9.5: with refs/ank/ratify/<id> deleted in the governing repository, the governed one still listed the ADR as accepted and its check said ok; and of 28 shared ADRs, one scoped service-template:go.mod bound nothing because the template holds go.mod.jinja, with both corpora saying ok.

Decided on 2026-12-10: signals, under check --peers. Faults were considered and left: a clone of the peer made without the refs/ank/* refspec would turn every governed check red. The default check was considered and left: it reads no other repository today. The tree is read with git at the peer's default branch (ADR-09b9), never from the disk, as find --peers already reads the peer's entities.
