---
id: LOG-6ef6f8e98db7
type: log
title: "Ranking: the mechanisms by git processes removed on show <id>, status, context and find <word>"
created: 2026-12-20T20:12:35Z
author: claude-code/opus-5.5+task-1438-git-cost
scope:
  - bench/git-cost/**
about: TASK-14384a44d91d
seq: 7
schema: 4
version: 1
---

 together (24 at 1d91b58e: 4 + 8 + 6 + 6), from LOG-40c2937484f7's table; the input of an ADR for Sean to ratify.

1. gix for reads: 24 of 24 (show -4, status -8, context -6, find -6; check -17). Heaviest cost: 102 more crates, binary +4 MB, held to gix <= 0.75 by the serde =1.0.210 pin, ank's own peak +3.1 MB, and it overturns ADR-9307e5d214a7's "never through a library".
2. asking a running ank watch: 20 net of 24 (24 gross; status nets -4 because the stand-in's stale config answer made it re-fetch, +4 processes, measured). Forbidden as specified by ADR-24e21cb83793 (no query surface, nothing depends on it); its compatible form, a watcher keeping warm a cache the CLI reads, is candidate 4 kept warm and removes no more than 4 does.
3. reading refs/ank/* and packed-refs directly, git under reftable: 9 (show -1, status -4, context -2, find -2). No dependency; a second reading of git's ref formats, against ADR-9307e5d214a7's plumbing-through-the-binary rule, so an amendment; differs from git on a branch naming a non-commit and on a ref packed mid-read.
4. caching answers across invocations (git version on the binary's identity, the dirs on the .git found and its stats): 8 (-2 on every verb, log <id> to 0). No dependency, no decision in the way; key misses measured as risk: safe.directory ownership and an included core.worktree are not in the key.
5. merging calls: 4 (status -3, context -1, show and find 0). No dependency; its widened for-each-ref reads every branch and tag.
5. one cat-file --batch-command session per verb: 4 (status -1, context -1, find -2, show 0; check -7). Needs git 2.36 against the 2.34 floor.

Stacked, each counted on the prototype: refs + cache = 17 of 24 (show 4 -> 1, status 8 -> 2, context 6 -> 2, find 6 -> 2); adding batch = 19 (context and find -> 1); adding merge as well = 19, nothing more on these four verbs. So without a library and without the watcher, show <id> ends at one git process (the record batch) and status at two (the remote config and the batch).

Beyond process counts, what show <id> could still shed (LOG-a38168e63780): the 223 records it batches where its five printed ids need about five, and the ~3.1 MB of index pages it reads materialising every row; neither is one of the six mechanisms, both are a verb paying for the answer it gives (ADR-f3d1).

Not verified: macOS and Windows (no /proc accounting; ptrace is Linux here; process counts are the portable part and would be the same calls); the prototype's answers against git on repositories other than this one (reftable, unborn HEAD, packed branches, worktrees: the fallbacks exist and were not exercised); gix on check's remaining six calls; wall, which another worker's load made a ratio only.
