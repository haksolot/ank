---
id: ADR-740cb38ecba5
type: adr
slug: git-stays-the-store-and-the-transport-and-the-ru
title: git stays the store and the transport, and the runtime handles branches, worktrees and merges so that nobody has to
created: 2026-12-30T18:10:59Z
author: claude-code/opus-5.6+plan
status: accepted
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-contract/src/verbs.rs
constraint: |
  git is the only store and the only transport: ank defines no version control of its own, a repository worked by ank is an ordinary git repository that any git client reads and continues, and the git binary is called, never a library. Corpus verbs still commit nothing. By default an agent commits in its own worktree and the runtime does the rest: it may create commits, branches and worktrees, one branch per task, cut from the integration branch, in the slot ADR-c9d2cb4aeefa gives; the branch name and the place of worktrees are settings, task/<id> and outside the repository by default. land.method is merge by default, or squash or rebase; under these two the landed commit names the commits it stands for, and ank says when a proof or an anchor names a commit that history no longer holds. No published branch is ever forced. A merge is first computed without a working tree by git merge-tree --write-tree, and one that conflicts moves no branch and becomes work. Each runtime operation records, under the git common directory, the refs it moved with their values before and after, and can be undone while nothing it moved was published. The runtime may call merge-tree, commit-tree, write-tree and worktree, and needs git 2.38; the corpus layer keeps ADR-9307e5d214a7 as it is.
amends: [ADR-4e7c25b1f639, ADR-9307e5d214a7]
ratified: abc41e0b6809
anchor: c0230a2be7443c8d819e05358a09cb672920d009
verified:
  - by: claude-code/opus-5.6+plan
    at: 2026-12-31T10:15:45Z
schema: 4
version: 5
---

Sean asked on 2026-12-30 to rethink versioning while staying compatible with git.

## The choice

What costs time is not how git stores history. It is that every agent handles branches, trees and conflicts by hand. So the storage stays, and the handling moves into ank: a worker sees a task, and never chooses a branch.

Two alternatives were set aside:

- **A version control of our own.** Every forge, editor and CI would need a bridge, and the corpus would lose what makes it portable.
- **Building on Jujutsu.** It is git compatible, and its operation log and its conflicts that do not stop the work are good ideas; the first is taken here as the journal. As a dependency it would be a second tool to install and a second model to teach, and ank's refs would be handled through it. Read about, not tried.

## Measured on 2026-12-30, Windows 11, one run each

- git merge-tree --write-tree of two branches of this repository: 0.14 s, with no working tree touched.
- git worktree add of this repository: 10.1 s and 29 MB, before any build. Hence the reuse.

## Why merge commits

Proofs name commits and older ratifications are commits found by subject. A rebase or a squash loses them, as CLAUDE.md records for this repository.

## What it changes in the two decisions it amends

ADR-4e7c25b1f639 says ank never commits. That stays true of every corpus verb. ADR-9307e5d214a7 lists the git commands allowed: four are added, for the runtime only, with their minimum version.

## Settings

Revised on 2026-12-30 under ADR-042465966555, before ratification: what was a rule here is now a default, and the reasons above are the reasons for the default.
