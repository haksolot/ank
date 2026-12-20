---
id: LOG-87e19ecea193
type: log
title: "Callers of context::held_in, and what each prints: (1) context.rs build, ank context: execution"
created: 2026-12-20T22:10:47Z
author: claude-code/opus-5.5+task-7ba9-held-in
scope:
  - crates/ank-cli/src/context.rs
  - crates/ank-cli/tests/**
  - crates/ank-cli/src/claim.rs
about: TASK-7ba906a7e482
seq: 5
schema: 4
version: 1
---

 mode headed by the held task's id, title and criterion, orientation otherwise; same for --json. (2) context.rs build_since, ank context --since: the cursor is the held claim's lease. (3) commands.rs find, ank find: the '*' marker on the held row. (4) commands.rs scope, ank scope: the '*' marker on the held row. (5) commands.rs recall, ank recall: the ADRs the held claim's context serves, named apart and unranked. Callers of claim::on_task (the HEAD of the verbs that act): status.rs (ank status: the claim line, also_held sorted by id already), commands.rs held_by and acting_on (ank log and ank release with no id: act on HEAD and warn naming the other live claims), done.rs (ank done with no id: refuses at 6 on two live claims before a verifier runs), claim.rs renewal (which verbs renew the lease), hooks.rs covered (the edit guard: whether HEAD's scope covers a path). Verbs that ACT on on_task's answer: log, release, done, the renewal, the hooks guard; their refusals on two live claims are unchanged (with_two_live_claims_no_verb_picks_one_in_silence green, its stamps pinned so HEAD stays FIRST). None of them now chooses by HashMap order: held_in takes max_by over head_key, a total order, on_task the same max over the refs.
