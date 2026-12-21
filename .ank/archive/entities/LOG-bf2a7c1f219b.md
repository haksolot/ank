---
id: LOG-bf2a7c1f219b
type: log
title: "Reads stay process-wide (orchestrator's decision). Against ADR-f51124ed593d's text: its title names"
created: 2026-12-21T14:15:07Z
author: claude-code/opus-5.5+task-b0f2-refs-direct
scope:
  - crates/ank-cli/src/git.rs
  - crates/ank-cli/tests/**
about: TASK-b0f279b3de88
seq: 5
schema: 4
version: 1
---

 a read verb, its constraint says every write and every other read still goes through the git binary. Writes do: no update-ref, push, hash-object -w or fetch is answered or altered here. The reads taken from the files inside a write verb are the same three reads the constraint names (refs/ank/ listing, symbolic-ref of HEAD and origin/HEAD, <HEAD|branch>^{commit}), the same as in a read verb. A stale file read cannot move a claim wrongly. (1) The witness every claim-plane write leases on is not one of those reads: claim::read_at (crates/ank-cli/src/claim.rs:550) and claim::current_object (claim.rs:669) run rev-parse --verify --quiet <ref> with no ^{commit}, a shape the reader declines, so git answers it. (2) The write carries that value as the expected old value: claim::update (claim.rs:646) runs update-ref <ref> <new> <old> (old empty = must not exist), which acquire_seeing (claim.rs:2229), put/put_at (claim.rs:808-823) and every renewal go through. The unwinding of a refused claim runs update-ref <ref> <old> <now> or -d <ref> <now> (claim.rs:2284-2285). delete_earlier_record runs update-ref -d <ref> <earlier> (claim.rs:1077). accept runs update-ref <ratify ref> <tag> <expect> (human.rs:9110), the reanchor update-ref ... <previous> <tag> (human.rs:9131), and a first write update-ref <ref> <tag> '' (human.rs:8739). The remote half leases the same witness with push --force-with-lease. (3) The one write without an old value is delete_at's update-ref -d <ref> (claim.rs:986). Its witness comes from current_object one line before, read by git, and its push leases on that witness. That is unchanged by this task. So if the plane were read stale, the worst outcome is a lost compare-and-swap that git reports, never a write over a ref that moved.
