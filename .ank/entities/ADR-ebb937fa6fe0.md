---
id: ADR-ebb937fa6fe0
type: adr
slug: a-verifier-result-belongs-to-the-content-it-read
title: "A verifier result belongs to the content it read: it is signed, it travels, and CI runs only what no trusted machine has passed"
created: 2026-12-30T18:11:02Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-cli/src/verify.rs
  - crates/ank-cli/src/done.rs
  - .github/workflows/**
constraint: |
  A verifier pass is keyed by the verifier's definition hash, the digest of the inputs it read and the platform it ran on, and by nothing about a commit, a branch or a pull request, so it counts wherever the same key is met. It leaves its machine only as an attestation signed by a machine key, carried under refs/ank/, and only for a run the runtime made itself on an integrated batch, never one a worker made. It is reused elsewhere when proof.trust names that machine; by default a machine trusts itself alone. CI is one executor among others: it asks ank which declared verifiers have no accepted pass for the content and the platform at hand, runs those, and signs what it ran. proof.always_ci names verifiers CI runs whatever was attested. proof.full_run sets when everything runs with nothing reused: where a foreign machine is trusted, every day and before every release by default. A full run that fails on the default branch is searched for the batch at fault and files a correction task. A failure is never recorded or reused as a pass, a verifier without inputs is keyed on the whole tree, and a reused pass always names the machine and run it came from.
amends: [ADR-7224dea611c1, ADR-a2faf59f6ce0]
ratified: 09643456a25d
anchor: fa6434540405ea3a12f457c5f42ac726d89ecfec
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:16:03Z
schema: 4
version: 4
---

Sean asked on 2026-12-30 to rethink CI for cost and cycle time. This is where most of the time is.

## Measured on this repository, 2026-12-30

- 24 successful runs on main and 44 on pull requests took about 10 h and 15 h of wall time.
- **47 of the last 100 merges on main have exactly the tree of the branch that was merged.** Their content had been tested, and the push tested it again.
- In the last pull request run, Windows took 1376 s, macOS 640 s and Linux 349 s, so one platform sets the wall.

This repository is public, and as far as I know GitHub does not bill standard runners there: here the gain is time. On a private repository it is money too.

## What it changes in the two decisions it amends

ADR-a2faf59f6ce0 already keys a pass by definition and content, on one machine. The key gains the platform, since a pass on Linux says nothing about Windows. ADR-7224dea611c1 withdrew attestations until something ran verifiers elsewhere. The runtime and CI are those executors, and trust is decided by who signed, where the earlier text asked for a hermetic image. Declaring an environment (#570) comes back with the sandbox, and is not decided here.

## The risk, stated

An undeclared input makes a pass wrong wherever it travels. Four things bound it: nothing foreign is trusted by default, only runs the runtime made itself travel, a repository may keep a verifier for CI, and the full run finds what the inputs miss. A fork cannot attest: it holds no declared key.

## Order

The key, then reading what is missing, then CI. Skipping the push run on main when its content already passed needs none of the rest and has a task of its own.

## What Sean chose, 2026-12-30

Five routes were compared: CI trusting only itself, trusting a person's machines for everything, trusting them with a periodic full run, choosing verifier by verifier, and running CI on the person's own machine. He chose the third with the fourth, and accepts its price: the default branch may stay broken for some hours, until the next full run, and a release never is, since everything runs before it. All of it is a setting under ADR-042465966555.

A worker runs on the same machine as the runtime and could write a false result. Hence the rule that only the runtime's own runs travel. It is solid only once workers run in a sandbox, which is not decided yet.

On this repository the gain is small, since the machine Sean would trust runs Linux and Windows sets the wall. It is large on a project tested on Linux alone.
