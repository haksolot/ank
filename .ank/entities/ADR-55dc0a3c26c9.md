---
id: ADR-55dc0a3c26c9
type: adr
slug: a-person-s-key-decides-and-a-machine-s-key-signs
title: A person's key decides and a machine's key signs work, and neither can stand for the other
created: 2026-12-30T18:11:00Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-cli/src/identity.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-core/src/config.rs
constraint: |
  Two kinds of key exist. A person's key, under signers:, ratifies, rejects and signs mandates. A machine's keys, under machines: in config.yml, sign what the runtime produces, and there are two: a work key for the commits of its workers and its merges, and a proof key for its attestations; each is declared and retired apart, and neither is accepted for the other's use. accept, reject and a mandate refuse a machine key, one key cannot be declared for two uses, and check faults a decision signed by a machine key. runtime.sign is machine by default; person uses the person's own git signing and off signs no work, each being that person's choice, shown by ank status and by the report. ank creates them as ed25519 SSH keys, per machine and user, kept in the reader's own configuration and never in a repository, without a passphrase unless one is asked for. Declaring and retiring one is a person's act, by date as for signers:. A worker's commits are signed through the runtime, and no private key is given to the worker's environment. The runtime assigns each worker its identity, a typed one, and each commit names its task and that identity.
amends: [ADR-5c6db7a161b8]
ratified: 4e30d47d1393
anchor: 8a12c6c50eaa9806290c4b05ce5d1d13d636e109
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:15:51Z
schema: 4
version: 6
---

Decided with Sean on 2026-12-30: a key dedicated to agents. A person's passphrase expires in the middle of a run and blocks every commit after it.

## Measured on 2026-12-30, in a throwaway repository

git signed a commit with a passphrase-free ed25519 SSH key in 0.27 s, commit included, and verified it against an allowed-signers file. commit-tree -S signs too, so the runtime can sign a merge it computed without a working tree.

## What each signature then says

- A person's: somebody decided this.
- A machine's: this machine's runtime produced this, for that task, with that identity.

It does not say which model wrote the code, or that the worker behaved. An identity in ANK_AGENT stays a declaration (ADR-3877fef1d662); here the runtime makes it instead of the worker.

## Limits, stated

The key has no passphrase, so whoever controls the user's account can sign with it. What bounds the damage is that it decides nothing, and that it is retired by date.

Keeping the key out of the worker's environment is meant to go through git's gpg.ssh.program, which would call ank. That path was **not tried**; the task that builds it proves it or comes back here. Without a sandbox, a worker of the same user could still read the file.

## AnkHub

A hub may show a decision waiting for a signature. It never holds a person's key. How a person signs from a browser is left open.

## Settings

Revised on 2026-12-30 under ADR-042465966555, before ratification. Who signs the work is a choice. That a machine key cannot decide stays fixed, for it is what the two kinds of signature mean.

## What Sean chose, 2026-12-30

Five routes were compared: a machine key without a passphrase, one with a passphrase typed at launch, a key held by the machine's TPM, a key made for each mandate, and the person's own key. He chose the first as the default, the second staying a setting, and keeps the key per mandate for later, for machines that live only as long as a run.

He also chose two keys rather than one. A stolen work key lets code pass for an agent's. A stolen proof key fabricates passes that CI may trust (proof.trust). The second is worse, so it is held apart, retired apart, and never needed by a worker.
