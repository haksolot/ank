---
id: SPEC-314a115b7abb
type: spec
slug: storage-and-search
title: Storage and search
created: 2026-12-20T13:22:06Z
author: claude-code/opus-5.5+task-b21c-specs
status: accepted
scope:
  - crates/ank-cli/src/store.rs
  - crates/ank-cli/src/index.rs
  - crates/ank-cli/src/repo.rs
  - crates/ank-cli/src/config.rs
references: [SPEC-a13982bca401, SPEC-49a0cb7a7bea, ADR-467ce7e9cda1, ADR-1556aaffe0c5, ADR-3abc4b33153f, ADR-3db9735a7036, ADR-eae4a2a41862, ADR-62243a3a8ab5]
supersedes: SPEC-3252ad5a72e3
ratified: 6c9e9ea155fe
anchor: b6b897748f70aacdd4bf76f4cee55daa40480452
verified:
  - by: haksolot@vmi3223161
    at: 2026-12-20T14:37:40Z
schema: 4
version: 2
---

One of the ten documents that carry the Ank specification (ADR-5a690829388d).
This one carries **§6 entire**: the layout of `.ank/`, the two previous shapes
read for one window, the archive as a second root read on demand, atomic writes
and the index, the weight a corpus declares, how an invocation resolves which
corpus it is in, and the three levels of search.

## What this revision changes

It supersedes SPEC-3252ad5a72e3 on two points, and on nothing else: every other
paragraph is carried forward as that document wrote it, the one-index-file-per-
schema revision it made to SPEC-7edbdf871408 included (ADR-3db9735a7036).

- **The three levels of search.** Level 2 stays lexical and gains a second
  verb: `find` is a filter that narrows, as it always was, and `ank recall` is a
  ranked OR over several formulations, with the neighbours of what it finds
  listed apart and never ranked (ADR-eae4a2a41862, ADR-62243a3a8ab5). Level 3,
  semantic, stays explicitly out of scope, and the measurements of 2026-12-06
  stand beside the two reasons it already gave. The archive paragraph names
  `recall --all` among the doors, since it is the one more verb that reaches the
  archive when asked to.
- **What the index carries.** The index paragraph names the table of edges
  recall's neighbours are read from: the links somebody wrote, and never one
  inferred.

This revision is written ahead of the binary that obeys it, and is ratified
once that binary lands: `ank recall` and the table of edges are the work of
TASK-a510c7672b73 and TASK-8f92c1fc9a86.

## Why this stands alone, and why it is not merged with synchronisation

It is a section this decomposition leaves exactly as it found it, and the reason
is that it passes the test in both directions against the document it is closest
to.

Storage answers **where a byte lives and how it is found**: one flat directory,
the file name is the id, the walk up for the first `.ank/`, the index that is
derived and disposable. Synchronisation answers **who may write it and when it
becomes everybody's**: refs, leases, pushes, the default branch. A reader
repairing a claim ref needs none of the index lifecycle; a reader implementing
the walk needs nothing about levels 0 and 1.

The one place they touch is a path — the pruning predicate reads a task file as
it appears on the default branch, at the path this document fixes — and a path
named across a boundary is a reference, which is what the field is for. That is
the difference between two documents that cite each other and one document
pretending to be two.

**What keeps this whole is the layout rule itself.** The layout is fixed and not
configured, so that a third-party reader can find a file without parsing
anything first; the entries of an entity are a query rather than an address; and
both previous shapes are read for one window and never written. Those three are
one argument about addressing, and no boundary inside them would leave either
side readable.

## What it rests on

- **The data model** — ids, the kind registry, and the entities this layout
  stores.
- **The CLI surface** — `migrate` and `archive`, the verbs this document names
  as the commands a finding points to, `find --all` and `recall --all`, the
  flags that reach the archive, and `recall`, the second verb of level 2.
- **ADR-467ce7e9cda1** — the archive directory, what is cold, the digest an
  archived file is held to, and the weight budget.
- **ADR-1556aaffe0c5** — freshness decided by stat before hash, and the racy
  rule.
- **ADR-3abc4b33153f** — the tree a scope glob is confronted with, and the
  signal for a scope only ignored files keep alive.
- **ADR-3db9735a7036** — one index file per schema, and the archived digests
  a new one takes over.
- **ADR-62243a3a8ab5** — what `recall` serves and what it never becomes: an
  answer that informs, read from the derived index, and never a constraint.

---

## 6. Storage and search

```
.ank/
  config.yml
  allowed_signers      # public keys allowed to ratify (§8), versioned
  entities/TASK-<id>.md
  entities/ADR-<id>.md
  entities/SPEC-<id>.md
  entities/LOG-<id>.md # one entry of the work trace, written once (§3)
  log/<id>.md          # the previous shape of the trace, read for one window (§3)
  archive/entities/<ID>.md  # the cold half, same format, read on demand, never rewritten
  index.db.<N>         # derived, disposable, one per index schema, gitignored by init (§9)
```

**Flat tree.** Attachment happens through `scope`, not through location. One entity can constrain several modules; a tree mirroring the code would force a single parent and break at the first refactor.

**One directory, and no per-kind subdirectory** (ADR-c9f9d0d6f05d). The kind is in the id prefix, which is in the file name, which the store already cross-checks against the id inside the file; a directory would be a third statement of the same fact, and the only thing a third copy can do is disagree with the first two. Every hot entity therefore lives at `.ank/entities/<ID>.md`, whatever its kind, and the file name is the id; the archive below is the one other root, and it is flat by the same rule. Since the directory no longer states the kind, the file-name / id cross-check is the only thing left doing it, and it stays exactly as strict: a file whose name does not match the id inside it is refused.

**An entity's entries are a query, not a path.** They are the entities of kind `log` whose `about` names it, ordered by `created`, then `seq`, then the identifier (§3), which is the one place this layout gives up an address computed from an id: the previous shape put a whole log at `.ank/log/<ID>.md`, arithmetic on the entity's own id and no lookup. What the index answers cheaply, a reader without one answers by reading the directory, which is what it does for every other question about a set of entities.

**The previous shape is read for one window**, on the same terms and for the same reason as the previous layout below: a reader accepts a `.ank/log/` a former release wrote, a writer never produces one, and an entity's entries are the union of the two sources with none counted twice. A corpus still holding one is a `check` finding naming the command that moves it, a signal and not a fault.

**The command it names is `ank migrate`, and that is the one place a verb is warranted where the entity layout needed none.** The layout below moves with `git mv`: the same file, a different directory, and the reader accepting both does the rest. A line becoming an entity is a rewrite — an id allocated per entry, a message split across `title` and the body, a scope copied from the subject — and no shell command performs it. The verb is bounded by that: it reads `.ank/log/<ID>.md`, writes one entity per line, removes the file it read, and asserts the entry count equal before and after with every message compared byte for byte to the line it came from. A log file the grammar refuses **stops the migration naming it** rather than being skipped, because the parser refuses a whole file on its first malformed line and a file quietly dropped would take every sound entry beside it. It writes files and never commits (§12), so what it leaves is a working tree the caller reviews in one go.

**The layout is fixed, not configured.** A layout read from `config.yml` was asked for and is the one thing to refuse: every third-party reader would have to parse the configuration before it could find a file, which is the exact coupling the format exists to avoid, and the conformance suite would stop being something anybody can run against a directory. Flat and fixed, or the format is not a format.

**The previous layout is read for one window.** Corpora exist at `.ank/tasks/TASK-<id>.md` and `.ank/adr/ADR-<id>.md`. **A reader accepts them; a writer never produces them.** A corpus holding both is read as one corpus, with no entity counted twice. A corpus still in the previous layout is a `check` finding naming the command that moves it — a **signal and not a fault**, because such a corpus still parses, still round-trips and still answers every verb, and reddening a pipeline over a file location is the kind of finding that teaches a reader to stop reading `check`.

The dual read is a **window, not a feature**: it exists for the one release across which an existing corpus moves. A migration verb was rejected for the opposite reason — a permanent surface for a temporary problem, where the reader accepting both layouts does the same work with no surface at all.

The index is derived and carries the path already, so it rebuilds from either layout and nothing about it migrates. It is one file per index schema, `.ank/index.db.<N>`: a binary opens only the file of its own schema and never another, so binaries of two schemas sharing a corpus each keep their own index warm instead of rebuilding each other's, and a file a binary creates takes the archived digests from the newest older one (ADR-3db9735a7036). The unsuffixed `.ank/index.db` a former release wrote is left where it is, disposable like the rest.

### The archive: a second fixed root, read on demand

**`.ank/archive/entities/<ID>.md` is a second fixed, flat directory in the same format as `.ank/entities/`** (ADR-467ce7e9cda1): one file per entity, the file name is the id, and the file is readable with no parser and no tool. It is fixed and not configured for the reason the layout above is, and it is a directory rather than a packfile or a walk of git history because either of those breaks the promise this section exists to keep: a packfile needs a parser to find a file, and history needs git, which a reader of the format is not required to have. The store pays for it what it already pays for the previous layout: two roots, the canonical one first.

**What is cold, and nothing else.** A superseded document is cold. A log entry is cold with its subject: an entry about a superseded document, about a task done on the default branch, or about an entity the archive already holds. **A task is never cold**: a done task is the record `check`, `attest` and the proof refs point at, and the freeze of its criterion is what `done` is anchored to, so moving it would move the thing every anchor names. Its trace can go, because the trace is read by whoever asks and by nothing that runs on every verb. An entry never outlives its subject in the hot corpus: an entry copied its subject's scope when it was written and answers `ank log <id>` beside it, and leaving it hot while its subject is not puts the trace on the path every verb walks and turns the copied scope into a dead one.

**Read on demand and never by default.** The readers every verb shares, the listing, the prefix resolution and the load of the hot corpus, answer exactly what they answered before the archive existed, so no verb that writes can land on an archived entity by accident. The index does not walk the archive unless it is opened for it. Four verbs are the door: `ank show <id>` and `ank log <id>` resolve an id into both roots, `ank find --all` lists the archive beside the hot corpus, each archived row marked (`(archived)` in text, `archived: true` under `--json`), and `ank recall --all` ranks it beside the hot corpus on the same terms; without `--all` the archive is neither read nor listed. Moving a file into it therefore changes what a verb costs without changing what `show` answers. An id present in both roots is one entity, read hot.

**Resolved against both roots wherever an id is resolved, `check` included.** A reference, a supersession, a blocker and the subject of an entry that name an archived entity are never reported as naming nothing, and the entries that account for a hot entity (its creation record, the discrepancies recorded against its criterion) are read from both roots. `check` learns what the archive holds from its file names and never from its content. A scope naming `.ank/entities/<ID>.md` for an entity since archived is not a dead scope: the entity is still there, one directory over, and each archived file is confronted with scopes at the address it had hot. A resolution that read only the hot corpus would report the archive as nonexistence, which is the one answer worse than a slow one.

**An archived file is immutable, and verified by digest.** It is never parsed again once archived: the index reads it once when it arrives, and the content hash it records then is the file's digest and is never updated afterwards. `check` reads every archived file in full and compares its hash with that digest; a file whose bytes no longer match is **a fault**, naming `git checkout -- .ank/archive/entities/<ID>.md` to restore it, because an archived entity is never edited. Until it is restored, every open that asks for the archive hashes that file again rather than taking the edit in.

**The command that moves it is `ank archive`.** It computes the cold set by the rule above, moves each file from `.ank/entities/` to `.ank/archive/entities/` with its bytes unchanged, and `--dry-run` prints the same list and moves nothing. It writes files and never commits (§12): the caller runs `git add -A .ank`, commits, and lands the move by pull request, because deciding what the hot corpus holds is a human reviewing a diff, as a ratification is. A second run finds nothing cold. It refuses an entity the archive already holds (code 1), because a move never chooses between two copies. A hot entity that is cold by the rule is a `check` finding naming `ank archive` — **a signal and not a fault**, for the reason every layout finding is one: the corpus still answers every verb.

**Atomic writes** (write-then-rename), under a file lock for the duration of the read-compare-write cycle — that is what makes the `version` compare-and-swap effective, since write-then-rename alone compares nothing.

**Derived SQLite index**, fully rebuildable from the files. It is never the source of truth. Beside a row and the FTS5 table per entity it carries **a table of edges**, `(source, target, kind)`, written in the transaction that writes the entity's row: `supersedes`, `amends`, `blocked_by`, `about` and `references`, read off the fields, and `cites`, a full minted identifier written in prose, resolved only when exactly one entity carries it. An edge is a link somebody wrote and never one inferred (ADR-62243a3a8ab5): it is derived like every other row, rebuilt from the files with them, and the schema that adds it is a new index schema, so it lands in a file of its own (ADR-3db9735a7036). It is what `recall` lists neighbours and the head of a succession from, and nothing reads it to decide what binds.

**Index lifecycle, fixed** (formerly open point 1): the index stores a content hash per entity file, and **the hash stays the record of freshness**. Every command that opens the index compares the files on disk against those hashes and incrementally reindexes what diverged — the index is therefore always up to date *at read time*, with no daemon and no watcher. The walk covers the hot corpus and the previous layout, and the archive only when the verb was asked for it. An index that is absent or of an unknown schema is rebuilt silently: deleting it is always a safe operation.

**A stat is taken before the hash, and may only say unchanged** (ADR-1556aaffe0c5). Beside each hash the index records the file's mtime, size and inode, and beside the rows it records the instant of its own last write. On open, a file is **not read** when all three fields are known on both sides and equal to the row, and its mtime is **strictly older** than that last write: the hash the row holds is its hash. Anything else — a field that differs, a field either side cannot state, no last write recorded, an mtime at or after it — reads and hashes the file exactly as a stat-less index would. A file whose hash matches and whose stat moved has its stat recorded again, so the next open can let the stat vouch rather than hash it on every one. The stat is taken before the bytes are read, so that the stat recorded is never newer than the bytes hashed. Without this every verb reads and hashes every file on every open, a cost linear in the corpus and paid by a verb that answers about one task.

**The racy rule is git's, for git's reason.** A rewrite in place, to the same size, inside one tick of a coarse clock leaves every field of the stat equal, and the only thing that betrays it is that the index cannot have seen the file after its own write. So a file whose mtime is not strictly older than the index's last write is one the index cannot vouch for, and it is hashed. The last write is **read off `index.db` itself**, from the clock of the filesystem the corpus is on and never from the wall clock of the process, since the comparison is between two timestamps that filesystem assigned. Recording it is itself a write that moves the file's mtime past the value recorded, and that is the safe direction: an earlier last write makes fewer files strictly older than it, which means more hashing and never a stat vouching for a file it should not; a recording that fails leaves the previous, earlier value. A coarse mtime widens the racy window and an unavailable field is a mismatch — on Windows the inode is the file index NTFS assigns, read through the handle — and both fall back to the hash: more hashing, never a stale answer.

**`check` takes no stat shortcut, because its answer is the corpus.** It reads and parses every hot entity file itself, through the store rather than through the index's rows, and it hashes every archived file in full against its digest. It opens the index for what it may not parse, the digests and the entries of the archive, and that open is an ordinary one. ADR-1556aaffe0c5 words this as `check` reindexing fully; what the binary does is read the files outright, which is the same guarantee — no finding of `check` ever rests on a stat — reached without rebuilding a cache it does not read from.

### Weight

**A corpus declares the weight it may grow to, and `check` says when it has** (ADR-467ce7e9cda1). `config.yml` carries `weight: {hot_files, plane_bytes}`, read and written with `ank config weight.hot_files` and `ank config weight.plane_bytes`. A counter left out takes its default, 3000 files and 4000000 bytes, exactly as an absent `context_budget` does, so a corpus that predates the key is still weighed.

- **`hot_files`** counts the entity files under `.ank/entities/`. The previous layout is not counted, since it has a signal of its own and counting it here would report one file location twice, and the archive is not counted, since leaving the hot path is what archiving is for.
- **`plane_bytes`** counts the bytes of the claim and proof records under `refs/ank/` (§7), each object once, as the read `check` already makes of them. A watcher's mirror and the records of what a remote check saw are a copy of somebody else's plane and are not weighed here.

`check --json` carries both counts, `hot_files` and `plane_bytes`, whether or not either is over. A corpus **over** a budget — at it is not over — is **a signal and never a fault**, because a heavy corpus answers every verb correctly, only more slowly. The signal names what grew and the verb that resolves it: `ank archive` for the hot files, and `ank attest <id> --compact --detached` for the records, with the heaviest proof refs named one per line. The attention budget of §5 turned a silent overflow into a finding that names the fact the corpus outgrew, and weight gets the same treatment: bloat stops being something a reader discovers by timing a verb.

### Resolving the repository

Every invocation begins by answering which corpus it is in, and the answer is derived from the working directory rather than configured.

**The walk.** With no `--repo`, resolution starts at the working directory and walks up, parent by parent, to the **first** directory containing a `.ank/`. That directory is the root and the corpus is `<root>/.ank/`. It is git's rule for `.git`, for git's reason: an agent is launched in whatever subdirectory the work happens to be in, and a corpus that had to be named would be a flag on every command.

**What stops it** is the first `.ank/` and nothing else — not a `.git/`, not a workspace manifest, not a mount point. The walk ends at the filesystem root, and ending there is a generic error (code 1) naming `ank init`. Nothing is created implicitly: a corpus that appears because a command ran in the wrong directory is worse than a refusal.

**`--repo <path>` short-circuits the walk** without ever contradicting it. The path given must itself contain a `.ank/`, and resolution stops there with no walk at all. The `.ank/` directory is accepted in place of its parent, since being off by one level is the likely mistake and refusing it would gain nothing. A path holding no corpus is the same code 1 naming the same command.

**A corpus may live outside the tree it anchors, and where it lives is declared** (ADR-96174f1ac2b7). The declaration is a map held outside the repository -- `%APPDATA%\\ank\\corpora.yml` on Windows, `$XDG_CONFIG_HOME/ank/corpora.yml` or `$HOME/.config/ank/corpora.yml` elsewhere -- with one entry per repository, keyed on the repository identity of §7 and never on a path, a remote URL or a slug derived from one. That the file is outside the repository is the whole promise it keeps: a pointer committed in the code repository would be the more useful design for a team wanting shared context, and it is precisely the trace the request refuses.

**So resolution has four cases, in this order.** `--repo` given, which short-circuits everything as it always did. A declaration whose key is this repository's identity, which short-circuits the walk the same way and answers with the corpus it names, anchored to the work tree the caller is standing in. No declaration, which is the walk above, unchanged. Neither, which is the refusal above, unchanged.

**A key that is not an identity is refused by name**, with the command that prints the right one. A remote URL fails every test a path fails and fails it in more ways -- one clone over ssh and one over https key differently, a fork keys differently from its upstream, a rename on the forge silently orphans the declaration, a repository with no remote has no key at all -- and a tree with no history has no identity rather than a fallback that every historyless tree on a machine would share. A wrong key that merely matched nothing would leave the corpus quietly not found, which is the one outcome worse than a refusal.

**A declaration naming a path that holds no corpus is a refusal naming that path**, and never a fallback to the walk: falling back would make a typo in the map indistinguishable from having no map at all.

**Where a corpus also exists in the tree, the declaration answers and both roots are named** on standard error. No verb fails, `--quiet` silences the line like every other note, and what stdout and `--json` carry is byte for byte what the same corpus answers reached any other way -- the note says where the answer came from and never what it is.

**Nothing is asked of git until a declaration exists to match**, which is what keeps "git per verb, never at startup" (ADR-9307e5d214a7) true here. A reader who has declared nothing pays a file that is not there; past that, the identity is a git process, and its absence is not a refusal but a directory that matches no declaration and falls through to the walk.

**A corpus outside the working directory's repository is warned about, not refused.** Because the walk stops at the first `.ank/` and at nothing else, a checkout nested inside another repository silently resolves the outer corpus. That is not merely reading the wrong files: claims are refs (§7), so they land in the resolved root's repository and never in the one holding the code being changed, and the inner repository ends with no ank ref at all. So the walk compares the two and, when they differ, prints a warning naming the resolved root and the two ways out — `ank init` here, or `--repo` to confirm the corpus was meant. Four properties, each load-bearing:

- **Only on the walk.** `--repo` is the caller saying which corpus they mean, and warning about an answer asked for by name would fire forever in the one layout this behaviour makes usable: a single `.ank/` above several checkouts, with scopes written `repoA/src/**`. That layout was never designed for and is not forbidden either; naming `--repo` once is what separates it from the accident.
- **Compared on the git common directory, not the toplevel.** A linked worktree has a toplevel of its own and shares `refs/` with the checkout that made it, so comparing toplevels would report two worktrees of one repository as two repositories. The question being asked is where a claim ref lands (§7), and that is the common directory. A working directory in no repository at all is a legible answer too, and says so in its own words.
- **On standard error.** It is no part of any verb's answer, and §4 requires `--json` to stay byte-for-byte what a caller's parser already reads; a line on stdout would break every one of them to say something no parser asked for. `--quiet` silences it.
- **It degrades and never fails** (§2). The walk succeeded, and the caller may well have meant it.

### The corpus, and the tree it is anchored to

**A corpus has a location and an anchor, and they are two facts** (ADR-9e56318631f3). The location is the directory holding `.ank/`, which the walk above resolves. The anchor is the tree the corpus constrains. Until a corpus could be put anywhere but beside its code the two were the same directory, and nothing had to say which one a question meant.

Four things are confronted with a filesystem, and all four resolve against the **work tree**:

- **A scope glob.** §3 makes scope the only attachment because a glob is confronted with the files of the code where a label is confronted with somebody remembering it. Inside a repository those files are the ones git counts as the work tree, tracked and untracked, minus what the ignore rules name and minus what is gone from disk (ADR-3abc4b33153f): a build output, a virtual environment or a cache of media only this checkout carries is no part of the code a clean clone meets, and a scope alive on it alone would be alive on one laptop and in no CI. Outside a repository it is a walk of the filesystem. Held against a corpus directory instead, every scope in it matches nothing, which §11 reports as a dead scope: a fault on a constraint, and one nothing could repair. A dead scope whose glob matches files on disk that git ignores is the exception, and a signal: it names one of them and `git check-ignore -v <path>`, the command that shows the rule.
- **The path argument of a path-taking verb**, and with it the hint that names an absolute path back relative to the tree it was absolute in.
- **The working directory of a verifier.** A test command run in a directory of entity files is not a failing test, it is a category error.
- **The commit a `commit:` proof names.** §8 makes `commit:` the one proof type confronted with git, and the commit it names is one of the code. Looked up anywhere else it is not a weak proof but an unfindable one.

Three resolve against the **corpus directory**:

- **`refs/ank/*`.** Claims and proofs live in refs and stay per repository (§7), so that nothing is arbitrated across a boundary the refs cannot reach. That boundary is the corpus: whoever shares it is whoever arbitrates over its tasks.
- **The corpus's own drift from its default branch**, which is the question the paragraphs above answer, read of the corpus's checkout and not of the code's.
- **Every entity path handed to git**, which comes from the store rather than from a literal, and the store is rooted in the corpus.

**The divergence is named, never derived.** `--worktree <path>` (§4) says which tree, and absent it the work tree is the corpus's own directory. That default is what leaves every corpus written before the flag existed resolving exactly as it did, and it is what keeps the layout described above usable: one `.ank/` standing over several checkouts, with scopes written `repoA/src/**`, is a corpus whose work tree is its own directory, and a work tree read off the caller's current directory would have killed that layout without anybody deciding to. `--repo` and `--worktree` therefore imply each other in neither direction.

**Git is asked of the work tree by the verb that needs it there, and never at startup** (ADR-9307e5d214a7). `done` and `attest` are the verbs that cannot answer without it: both look up a `commit:` proof, and `done` takes the scope hash there as well. A work tree that is no repository is refused by them, **named as the work tree**, because "not inside a git repository" said of a corpus that plainly is one sends a reader to look in the wrong place. Every other verb answers anyway. One that confronts a scope asks git which files the work tree counts, in a fixed number of processes whatever the corpus holds (ADR-cc65f1388a71), and walks the filesystem instead where there is no repository to ask, or where git answers with nothing; only the *explanation* of a dead scope needs a history to read.

### Three levels of search

1. **Scope resolution** — glob matching, deterministic, zero ambiguity. Covers the bulk of cases; this is what `context` does, and it is the only level that answers what binds.
2. **Lexical search** (FTS5) — fast, local, explainable and reproducible, over the derived index and nothing else. It has two verbs, because it answers two questions.
   - **`find` is a filter that narrows.** Every word given is one more condition, an AND of prefixes, so each word removes rows and none adds any, and with no query it lists everything. The scripts and listings built on it expect exactly that, and it is left as it is.
   - **`recall` is a ranked OR over several formulations** (ADR-eae4a2a41862, ADR-62243a3a8ab5). Each positional argument is one formulation of a question put in words. A formulation is lowercased, split into terms, stripped of a fixed English stop-word list compiled into the binary, capped at 64 distinct terms, and searched as an OR of quoted terms over the same FTS5 table with the weights `find` uses, ranked by bm25; a formulation left empty finds nothing. The formulations are fused by reciprocal rank, with k = 60 in integer arithmetic and the identifier breaking ties, so two runs print one order. A superseded document is never served alone: the accepted head of its succession answers in its place, once, naming the retired document the query found. **The neighbours of what it finds are listed apart**: entities one edge of the index away from the first cards, in a section of their own, and never ranked because of an edge. Everything it prints is informative: it writes no file and no ref, enters no frozen hash, loads no model, starts no process and reaches no network, and it says on its first line and on every `--json` row that nothing in it binds.
3. **Semantic** — explicitly out of scope. It would impose an embedding model (loss of agnosticism) and non-deterministic ranking, which reintroduces exactly the uncertainty the tool is trying to eliminate. **And it was measured, and lost** (ADR-eae4a2a41862, ADR-62243a3a8ab5). On this corpus on 2026-12-06, 4309 entities: `find`, an AND of prefixes, returned nothing for 88 of 90 questions put in natural language and for all 90 paraphrases; an OR ranked by bm25 over the same FTS5 table reached recall@10 0.92 on the questions; on 90 paraphrases avoiding the target's words, one lexical query reached 0.41 and the query plus three reformulations written blind by an agent, fused by rank, 0.86. Lexical fused with local embeddings (all-MiniLM-L6-v2, bge-small-en-v1.5) reached 0.59, and a cross-encoder over that 0.57, after 7 to 23 minutes of cold encoding against under one second to build the FTS5 index. The reader of `recall` is a language model, which already knows synonyms and can guess a project's vocabulary: the semantic layer is the agent writing several formulations, and the binary stays lexical. Neighbours mixed into the ranking lowered MRR from 0.53 to 0.47 on 533 tasks and what their prose cites, and raised recall@20 from 0.63 to 0.71 listed apart, which is why level 2 lists them apart.
