---
id: LOG-7d2b7addd40c
type: log
title: Measured 2026-12-20, ank 0.9.5 at 85cae7ce (target/debug/ank of this tree), git 2.47.3, lab under
created: 2026-12-20T13:39:25Z
author: claude-code/opus-5.5+task-fd59-fork-claim
scope:
  - CONTRIBUTING.md
about: TASK-fd59980cb88f
seq: 1
schema: 4
version: 1
---

 $TMPDIR/fork-lab: bare up.git seeded by a maintainer clone (ank init, one task, --no-verify), then two models of a clone without push access to refs/ank/*. Model A: up.git pre-receive hook refusing refs/ank/* (the report-status refusal a GitHub ruleset or a hook sends: remote rejected). Model B: plain clone with remote.origin.pushurl=/nonexistent/denied.git, push exits 128 with no status line: the shape GitHub gives a contributor with no write permission or no credential, refused before receive-pack. Both: ank claim exits 9, stderr 'error[9]: the remote refused the claim of <id> (pre-receive hook declined); nothing was claimed' (A) / '(the push never reached the remote's update; git push --dry-run origin +<oid>:refs/ank/claims/<id> shows why); nothing was claimed' (B); git for-each-ref refs/ank = 0 lines; ls-remote origin refs/ank/* = 0; ank status 'no claim'; ank log <id> <msg> exits 6 'no task in progress for this agent'; git status --porcelain empty (task file untouched). So no local claim, log and done closed.
