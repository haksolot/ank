---
id: TASK-ace613a2e9e9
type: task
slug: ank-recall-task-lists-the-log-entries-of-other-t
title: ank recall --task lists the log entries of other tasks whose scope meets the task's, archived ones included, as information
created: 2026-12-20T13:08:59Z
author: ZeDKouill3@claude
status: done
scope:
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/commands.rs
  - crates/ank-cli/src/human.rs
  - crates/ank-contract/src/verbs.rs
  - crates/ank-cli/tests/**
blocked_by: [TASK-a510c7672b73, TASK-8f92c1fc9a86]
done_criteria: |
  ank recall --task <id> prints, after the ranked cards and after RELATED, a section LOGS IN THIS SCOPE: the log entries about another task, whatever that task's status, whose scope meets the scope of task <id> by the rule ank context applies to an ADR's scope; at most 5, ordered by how narrow the meeting is, then most recent first, then by identifier. The narrowness of an entry is the count of tasks, live and archived, whose scope that entry meets, and a candidate is ranked by the narrowest entry of task <id> that meets its scope, fewest tasks first: a file meets few tasks and a directory glob many, and without this a scope that names a broad glob such as tests/** would fill the five places with whatever was logged last anywhere under it. each card gives the log id, the task it is about with that task's status, the log's title and an excerpt. The section opens with one line, never cut by the budget, saying that it is ordered by scope and not by value, and that every title in it, the one-line entries included, is to be read before the work starts: the binary cannot tell which entry matters most to the task, so the reader has to. After the five cards, the remaining qualifying entries follow in the same order, one line each giving the log id, the task it is about and the log's title, so that an entry ranked sixth is still seen by its title; the section ends with the count of qualifying entries and of those it showed. This tail is the first thing the budget cuts, and the count line is never cut. --json is whole: it carries every qualifying entry under scoped_logs, in that order, the first five marked card, with binding: false on every row. The section appears only with --task, which is what gives it a scope. It reads the archive without --all, unlike the ranked rows, and deliberately: ank done archives a task's log entries at the close, so the findings of every finished task sit in the archive, and without it the section would show only the logs of unfinished work. Scope meeting is a filter, like --scope, and not a link: the section follows no link, so ADR-62243a3a8ab5's rule that recall follows only links somebody wrote is untouched; it selects by the scopes people wrote, with the rule context applies to ADRs. Not listed: the task's own entries, which ank log <id> serves, and the entries the binary writes with nobody's words in them, the creation record and the done record with its proof; a release keeps its place, since its reason is somebody's. A log entry never enters the ranked rows because of this section. The page fits context_budget and announces a cut with the total. Tests through the binary: task A with scope x/** logs a finding and is done, so its entries are archived; task B, claimed on x/y.rs, whose title and criterion share no word with that log, sees it under LOGS IN THIS SCOPE with A's status; a closed task's log in the same scope appears with status closed; a log of a task in a disjoint scope does not appear; B's own entries and A's creation and done records do not appear; the opening line is present whenever the section is, and survives a context_budget that cuts the tail; with six qualifying entries five are cards and the sixth is a one-line entry carrying its title, in the same order on two runs, and --json carries all six; with a context_budget too small for the tail, the tail is cut and the count line still gives the total; with B scoped on x/y.rs and t/**, and more tasks scoped under t/** than on x/y.rs, an older entry of a task met through x/y.rs is listed before five newer entries of tasks met only through t/**; the count of refs under refs/ank/ and the bytes of every file under .ank/entities and .ank/archive are identical before and after; B's claim hashes are identical before and after.
criteria_by: creator
verify: [fmt-check, test-ank-core, test-ank-contract, test-ank-daemon, test-ank-mcp, test-ank-tui, test-ank-cli]
method: tdd
proof:
  - type: test
    ref: local/e3b0c44298fc@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: fmt-check@695ca51e4ab9
    via: verifier
  - type: test
    ref: local/3e12868b51ad@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-core@835b758e7ce5
    via: verifier
  - type: test
    ref: local/0b31dd7a2813@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-contract@0af4f641583a
    via: verifier
  - type: test
    ref: local/dc2faeadc546@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-daemon@5bd3959f3ef9
    via: verifier
  - type: test
    ref: local/408b960611a5@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-mcp@9352d5d025bc
    via: verifier
  - type: test
    ref: local/5311c0b371fd@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-tui@d5ab50cd6075
    via: verifier
  - type: test
    ref: local/4d882f050b9c@4195023
    tree: scope/b11f96a7e5ff
    criteria: 65b4e2fbfc23
    verifier: test-ank-cli@d77c7d375ea4
    via: verifier
schema: 4
version: 6
---

Proposed on #894 and agreed there. The gap: a task claimed on a scope another task already worked sees nothing of that task's ank log entries unless its agent guesses their words, and ank done archives those entries at the close, where recall reads only under --all.

Measured on TASK-98ee69819055 (#896): its four entries moved to .ank/archive/entities/ at ank done; two of the five entries it ends with were written by the binary itself, the creation record and the done record with its proof, which is why they are left out, or they would fill a section capped at 5.
