# The machine surface

For someone writing a tool that reads or drives an ank corpus, who has never
seen this repository: a board, an editor plugin, a dashboard, an agent harness,
anything that reads a corpus and shows it to somebody. A pipeline needs less
than this, and [Running ank in CI](ci.md) is the whole of it. A client with no
shell reaches the same verbs through [the MCP server](mcp.md), and [the
watcher](watch.md) is the optional process that tells a reader a corpus moved.

What costs such a reader real time to discover is below.

This repository ships no reader of its own (ADR-b472abab1abd). The terminal
reader is lazyank, in the repository
[haksolot/lazyank](https://github.com/haksolot/lazyank), and it stands exactly
where any reader stands: it runs a released `ank` with `--json`,
and learns that a corpus moved from the event stream [`ank watch`](watch.md)
serves. Nothing on this page is written for it in particular, and nothing it
needs is withheld from you.

## The entry point is `ank help --json`

Not this document, and not the source. The surface describes itself, and the
description is generated from the same table the binary dispatches from, so it
cannot fall behind what the binary does.

<!-- replay help -->

    $ ank help --json | cut -c1-64
    {"contract":1,"verbs":[{"name":"context","usage":"ank context [<

One verb, whole, is the shape of every entry:

<!-- replay help -->

    $ ank help close --json
    {"contract":1,"verbs":[{"name":"close","usage":"ank close <id>","summary":"closes a task that will never be done; --reason is mandatory","group":"shape the work","writes":"both","outside":"nothing","destructive":true,"open_world":false,"flags":[{"name":"--reason","short":null,"takes_value":true,"repeatable":false},{"name":"--json","short":"-j","takes_value":false,"repeatable":false},{"name":"--quiet","short":"-q","takes_value":false,"repeatable":false},{"name":"--repo","short":"-r","takes_value":true,"repeatable":false},{"name":"--worktree","short":null,"takes_value":true,"repeatable":false}],"notes":["the ref is not the whole product: a push that does not reach the remote leaves the write standing in this clone, and the verb exits 0; a remote that refuses the write is named with its reason"],"refuses":[{"code":7,"when":"no --reason: a closure nobody explained is one nobody can reopen"},{"code":2,"when":"no such entity, or the prefix matches more than one"},{"code":1,"when":"a flag this verb does not take, or a value the parser cannot read"},{"code":3,"when":"the entity moved between the read and the write: redo context, somebody else wrote"},{"code":9,"when":"git is absent or older than 2.34: an environment to repair, not work that failed"},{"code":6,"when":"the task is already closed or already done: neither is a state this verb moves out of"}],"kinds":[],"returns":[{"when":null,"fields":[{"name":"contract","type":"number","nullable":false,"when":null},{"name":"task","type":"string","nullable":false,"when":null},{"name":"status","type":"string","nullable":false,"when":null},{"name":"claim_revoked","type":"boolean","nullable":false,"when":null}]}]}]}

So a client can discover, without reading a line of Rust: every verb, its flags
and their short forms, the states it refuses on **with the code each returns**,
and the fields of the document that comes back.

**`kinds` is empty except where a verb writes several kinds of entity**, which
today is `new`. There each kind names the flags it takes, the ones whose absence
it refuses and the ones another kind owns, each with its code: an ADR without
`--constraint` is a 7 you can read before you meet it. `ank help new adr --json`
is the same document narrowed to that kind, flags, notes and refusals included.

**`returns` is a list, because a verb may answer two questions.** `config <key>`
reads and `config <key> <value>` writes; `log <id>` reads and `log <id> <message>`
appends; `show` over a task carries the `blocked_by` edges and over an ADR does
not, since a document carrying them empty would be answering a question nobody
asked. Over an ADR it carries `amends`, the ids it amends in part, and
`amended_by`, every accepted ADR amending it, both present and empty on an ADR
with neither, since every ADR answers that question; a spec and a log entry
carry neither. Each shape names the call that returns it in its `when`, which is `null`
where the verb has only one.

**`returns` is flat, with the path in the name.** A nested field appears as
`tasks` followed by `tasks.id` and `tasks.title`, in the order the document emits
them. No key in any document contains a dot, so a client that wants the tree
splits on one character. The reason it is flat rather than nested is that this
document describes its own output too, and a description that recursed into
itself would not terminate.

The type vocabulary is six words: `string`, `number`, `boolean`, `string[]`,
`object`, `object[]`. `nullable` is separate from the type and is load-bearing:
`null` and `""` are different answers, and a client that treats a nullable string
as a string breaks on the first detached HEAD it meets.

## Every document carries the contract version

    "contract": 1

It leads every `--json` document, and it is the field to read before deciding you
can read the rest.

Within one version a document may **gain** a field, and may never lose, rename or
retype one. So parse leniently, because an unknown field is not a breaking change
and your parser must not refuse one, and treat a change of this number as the
signal to look again.

It is not the version of the binary. `ank --version` says which build is in hand;
this says which shapes came out of it, and a release that changes no document
leaves it untouched.

## The exit codes

The semantics are in the code so a caller can route without parsing output. They
are stable, and `ank help --json` publishes which verb returns which. The table
is [the exit-code reference](exit-codes.md), generated from the enum that
declares them.

Two of them are the ones a loop must handle. **3** means "somebody moved, read
again". **4** means "take something else".

**6 and 7 are two codes on purpose.** In 6 the state forbids what you asked; in 7
the thing you asked for is legal and something it depends on is absent. `claim`
on a task with no `done_criteria` is a 7, because taking the task is legal and
the criterion it would freeze is not there. A client that conflates them reacts
wrongly to one of the two.

**9 is not a failure of the work.** git absent or too old, `sh` missing,
`$EDITOR` unset, a default branch that cannot be determined. Collapsing it into
"the command failed" sends somebody to fix sound code.

**1 has no reaction of its own to prescribe.** It is what a mistyped command
and an unparseable file both get, and a script that routes on it is guessing.

Every refusal names the exact command to run next, on stderr, and that is
stable too:

<!-- replay state
$ ank init
$ mkdir src && echo 'fn main() {}' > src/main.rs
$ ANK_AGENT=tool/1.0 ank new adr --title "Readers go through the CLI" --scope "src/**" --constraint "Read the corpus through the CLI, never through .ank/."
created ADR-57715ae64348 Readers go through the CLI
$ ANK_AGENT=tool/1.0 ank new task --title "The parser reads a corpus without opening a file" --scope "src/**" --criteria "The parser reads every file." --no-verify
created TASK-6da126c832be The parser reads a corpus without opening a file
$ ANK_AGENT=tool/1.0 ank amend TASK-6da1 --criteria "A caller reads every entity through the CLI."
amended TASK-6da126c832be done_criteria
$ ANK_AGENT=tool/1.0 ank claim TASK-6da1
claimed TASK-6da126c832be the-parser-reads-a-corpus-without-opening-a-file -> HEAD
$ ANK_AGENT=tool/1.0 ank log "the layout is not the contract"
logged LOG-c0f96bc669ae on TASK-6da126c832be
$ grep -l "^records: edit" .ank/entities/*.md
.ank/entities/LOG-e6c24bc5f3e2.md
-->

    $ ank show TASK-9999
    error[2]: entity not found: TASK-9999
      -> ank find TASK-9999

    $ ank claim TASK-6da1
    error[4]: TASK-6da126c832be held by tool/1.0 (expires in 30m)
      -> ank context

## A refusal leaves stdout empty, and stderr carries it as a document

Under `--json` a refusal writes **nothing at all** to stdout: zero bytes. The
code goes to the exit status, and stderr carries the refusal as one line, a
JSON document with the same fields the prose has:

<!-- replay state -->

    $ ank show TASK-9999 --json 2>/dev/null; echo "exit $?"
    exit 2
    $ ank show TASK-9999 --json
    {"contract":1,"error":{"code":2,"name":"NotFound","message":"entity not found: TASK-9999","next":["ank find TASK-9999"],"subject":"TASK-9999"}}

`code` and `name` come from the exit table, `message` is the prose's first
line, `next` lists in order every command the prose prints after `->`, and
`subject` is the entity or path refused, `null` when the refusal names
neither. So parse stdout once the code says 0, and parse the line on stderr
when it says anything else. Without `--json` stderr is the prose shown above,
byte for byte.

**A warning is the other case, and it does not all go to one stream.** There are
two kinds and the split is deliberate.

**The warnings about the corpus are in the document**, under a `warnings` array
of strings, with stderr left empty. Four verbs carry the field -- `context`,
`claim`, `log` in its appending form, and `release` -- and `ank help --json` is
where to read which, rather than this list:

<!-- replay overlap
$ ank init
$ mkdir src && echo 'fn main() {}' > src/main.rs
$ ank new task --title "One" --scope "src/**" --criteria "c" --no-verify
created TASK-efd813eedb23 One
$ ank new task --title "Two" --scope "src/**" --criteria "c" --no-verify
created TASK-0e6148ab8b03 Two
$ ANK_AGENT=tool/1.0 ank claim TASK-efd8
claimed TASK-efd813eedb23 one -> HEAD
-->

    $ ANK_AGENT=tool/2.0 ank claim TASK-0e61 --json
    {"contract":1,"task":"TASK-0e6148ab8b03","holder":"tool/2.0","expires":"2026-09-20T18:15:44Z","warnings":["tool/1.0 holds TASK-efd813eedb23, overlapping on src/**"]}

An intersecting claim is named and never refused (ADR-052accd6e3b2), so the fact
has to reach a caller somewhere it will be read, and under `--json` that is the
document rather than a stream a parser was told to ignore. The array is present
and empty when there is nothing to say, so a client reads it unconditionally.

**The warnings about the refs are on stderr, in both modes**, because they are
not the answer: a write whose ref did not reach the remote leaves the document
and the exit code exactly as they would have been. `done`, `release` and `close`
each owe one. Against an unreachable remote, with stderr sent to a file of its
own, `done` put the document on stdout and exited 0:

<!-- replay unreachable
$ ank init && ank config default_branch main
$ git add -A && git commit -q -m corpus && git remote add origin ../nowhere.git
$ git rev-parse --short HEAD
8db4465
$ ank new task --title "t" --scope "**" --criteria "c" --no-verify
created TASK-277368641a6e t
$ ank claim TASK-2773
-->

    $ ank done --proof commit:8db4465 --json 2>stderr.txt; echo "exit $?"
    {"contract":1,"task":"TASK-277368641a6e","status":"done","commit":"8db44652564828e480ea7e5be3768b14f9c03893","branch":"main","proofs":1,"outside_scope":[]}
    exit 0

and the warning on stderr, under `--json` one document per line keyed
`warning`, with the fields of a refusal less `code` and `name`:

<!-- replay unreachable -->

    $ cat stderr.txt
    {"contract":1,"warning":{"message":"claim not pushed: it holds in this clone only, and another clone can take the same task","next":[],"subject":null}}

So read stderr, and do not assume it is empty on success -- but do not look
there for what the document already carries. Without `--json` the same warning
is the line `warning: <message>`, followed by a `  -> ` line per command.

## The global flags

`ank help --json` carries every flag of every verb, so none of this is a list to
maintain by hand. Four flags are on nearly every verb, and what each one does is
worth stating once.

**`--json`, short `-j`**, on all 34 verbs. One line on stdout, never coloured.

**`--quiet`, short `-q`**, on all 34 verbs, and it *empties* stdout rather than
shortening it: `ank check` printed 340 bytes on one corpus, `ank check --quiet`
printed 0, and both exited 0. What is left is the exit code, which is the point
-- a caller that only routes on the code pays for no output at all. It does not
silence a refusal: `ank show TASK-9999 --quiet` still puts `error[2]` on stderr
and still exits 2. `--json` wins over it, so `--quiet --json` is still a
document.

**`--repo <path>`, short `-r`**, on 32 verbs: which corpus. `init` refuses it by
name, and `watch` takes its corpora from [its own declaration](watch.md).

**`--worktree <path>`, no short form**, on every verb but `watch`: which *tree*
that corpus is anchored to. `--repo` says where `.ank/` is; `--worktree` says
where a scope glob is confronted, where a path argument resolves, where a
verifier runs, and where a `commit:` proof is looked up (ADR-9e56318631f3). The
two are equal unless you separate them, and separating them shows: one corpus
whose single task is scoped `src/**`, checked against a tree that has `src/`,
reported 3 signals; checked against a tree that does not, 4, the extra one being
`scope 'src/**' matches no file yet`. That is the flag a tool wants when one
`.ank/` sits above several checkouts. A path that is not a directory is refused
at exit 1, naming the confusion the refusal exists for:

<!-- replay state -->

    $ ank status --worktree /nope/nope
    error[1]: --worktree /nope/nope is not a directory
      -> --worktree names the tree the corpus is anchored to, not its corpus

The remaining short forms belong to one verb or two and are read from `ank help
<verb> --json` rather than from here: `-c` for `--criteria`, `-b` for
`--blocked-by`, `-v` for `--verify`, `-p` for `--proof`, `-t` and `-s` for
`find`'s `--type` and `--status`, `-l` for `context --limit`, `-u` for `config
--unset`.

## A task's state is not in its file

This is the one that costs the most time, because a tool that gets it wrong
under-reports **silently**.

The file is the entity. The *state* is the file together with three things that
are not in it:

- `refs/ank/claims/<id>`, who holds the task and until when. A claim lives in a
  git ref and never in the file, so two clones arbitrate through the remote
  rather than through a field somebody has to merge.
- `refs/ank/proof/<id>`, proofs a pipeline attested without making a commit.
- the **log entities** whose `about` names the task, one file per entry, stored
  beside the entities and not inside them:

  <!-- replay state -->

      $ cat .ank/entities/LOG-c0f96bc669ae.md
      ---
      id: LOG-c0f96bc669ae
      type: log
      title: the layout is not the contract
      created: 2026-08-26T00:22:04Z
      author: tool/1.0
      scope:
        - src/**
      about: TASK-6da126c832be
      seq: 2
      schema: 4
      version: 1
      ---

  An entry carrying `records` is **machinery** rather than work: written by a
  verb that changed the entity's content, not by the agent holding it. This
  task carries two: the `create` record `new` wrote at its birth, and an `edit`,
  because the criterion in the file below was amended before a claim froze it.
  The edit's message is the whole of that accounting:

  <!-- replay state -->

      $ cat .ank/entities/LOG-e6c24bc5f3e2.md
      ---
      id: LOG-e6c24bc5f3e2
      type: log
      title: done_criteria (version 1 to 2, replaced b1f3aa97873c, produced 83947c872580)
      created: 2026-08-26T00:22:04Z
      author: tool/1.0
      scope:
        - src/**
      about: TASK-6da126c832be
      seq: 1
      records: edit
      schema: 4
      version: 1
      ---

Read the file alone and here is what you see:

<!-- replay state -->

    $ cat .ank/entities/TASK-6da126c832be.md
    ---
    id: TASK-6da126c832be
    type: task
    slug: the-parser-reads-a-corpus-without-opening-a-file
    title: The parser reads a corpus without opening a file
    created: 2026-08-26T00:22:04Z
    author: tool/1.0
    status: in_progress
    scope:
      - src/**
    blocked_by: []
    done_criteria: |
      A caller reads every entity through the CLI.
    criteria_by: creator
    schema: 4
    version: 3
    ---

`in_progress`, `version: 3`, and not one word about who is holding it, when the
lease expires, what they have learned, or what the two versions before this one
were. Ask the CLI instead and the same task answers whole:

<!-- replay state -->

    $ ank show TASK-6da1 --json
    {"contract":1,"id":"TASK-6da126c832be","coordination":"claimed by tool/1.0","blocked_by":[],"unblocks":[],"detached_proofs":[],"log_total":1,"log_shown":1,"log":[{"id":"LOG-c0f96bc669ae","timestamp":"2026-08-26T00:22:04Z","who":"tool/1.0","message":"the layout is not the contract","records":null}],"machinery":[{"id":"LOG-3a51d0c2b7e4","timestamp":"2026-08-26T00:22:04Z","who":"tool/1.0","message":"created (version 0 to 1, produced 5b0e7c93d1a2)","records":"create"},{"id":"LOG-e6c24bc5f3e2","timestamp":"2026-08-26T00:22:04Z","who":"tool/1.0","message":"done_criteria (version 1 to 2, replaced b1f3aa97873c, produced 83947c872580)","records":"edit"}],"content":"---\nid: TASK-6da126c832be\ntype: task\nslug: the-parser-reads-a-corpus-without-opening-a-file\ntitle: The parser reads a corpus without opening a file\ncreated: 2026-08-26T00:22:04Z\nauthor: tool/1.0\nstatus: in_progress\nscope:\n  - src/**\nblocked_by: []\ndone_criteria: |\n  A caller reads every entity through the CLI.\ncriteria_by: creator\nschema: 4\nversion: 3\n---\n"}

`coordination` came from the ref. `log` and `machinery` came from the log
entities, split on `records`: the work trace is what a holder wrote and is what
the budget is spent on, the machinery is what the verbs wrote and is listed
under it, so a task edited eight times does not answer "what did the last holder
learn" with eight mechanical lines. `records` is `null` on a work entry, and a
client reading `log` alone still sees the field. `log_total` and `log_shown`
count the work trace and never the machinery. `content` is the file, byte for
byte, so nothing is lost by going through the verb.

**So read through the CLI, not through the directory.** Not as a matter of taste:
a reader that walks `.ank/` is reading one of the three sources and will report a
held task as free.

If you do read the files, whether from a viewer with no binary to call or a parser
in another language, then read all three, and read the refs correctly: most of them are in
`.git/packed-refs` rather than under `.git/refs/`, and a reader that walks only
the loose ones finds almost none of them.

## `ank check` writes. Do not poll it

It prunes the claim refs it finds stale: orphans, and completion refs whose task
is `done` or `closed` on the default branch. The binary says so itself:

<!-- replay help -->

    $ ank help check
    ank check [<path>]
      the mechanical invariants: parse, round-trip, references, frozen fields, orphaned claims; prunes the claim refs it finds stale, so it writes
      flags:    --kind <v> --peers --all --strict
      global:   -j, --json -q, --quiet -r, --repo <v> --worktree <v>
      note:     exit 8 means findings; a signal alone leaves it 0
                the only verb that prunes refs/ank/claims: orphans, and completion refs whose task is done or closed on the default branch
                a signal kind firing on more entities than the smaller of 20 and five percent of the hot corpus, and on more than five, is reported once for the corpus, naming five and the command that lists the rest; a fault never is
                --kind <kind> lists the findings of that kind alone, one per entity and never folded; the exit code stays the whole corpus's
                by default check lists every fault and every owed signal, then one line counting the signals that owe nothing; --all lists every finding, --kind every finding of its kind, and --json every finding with owed on each; the exit code is the same in every case
                a signal is owed when its subject is unsettled work -- an open or in_progress task, a proposed ADR or spec, a task a live claim holds -- or when it names the command that clears it; a burst is owed while one entity it counts is unsettled; a fault always is
                a declared peer that cannot be read is a signal; --peers makes it a fault, for the CI job that checks the sibling out, and changes nothing else: a peer task its default branch does not hold yet stays what check says it is
                check.severity.<kind>: fault in config.yml reports every finding of that kind as a fault raised by the repository; only a kind check reports as a signal may be raised, and nothing lowers a fault
                --strict reports every signal as a fault for that run, and writes nothing: no claim ref is pruned and no remote repaired
      refuses:  the path names nothing inside this repository (1)
                the corpus carries at least one fault; a signal alone leaves the code at 0 (8)
                --kind names a word no rule of check answers to; the refusal lists the ones it does (7)

A dashboard refreshing every thirty seconds must not call it. `ank status` and
`ank find` are what a poll uses; `check` is the verb a human or a pipeline runs
deliberately.

**`ank show` is not a poll either, and for a different reason: it renews a
claim** when its subject is the task the caller holds, and so does `context`.
A screen nobody is sitting at would keep an abandoned claim alive all night, and
every other agent would go on reading the task as held. Which verbs move the
lease, measured, is [Claims and identity](claims.md#the-lease-and-what-renews-it).
Poll `status` and `find`; call `context` and `show` when somebody is actually
working.

**Two planes, and only one of them is precious.** What `check` prunes is the
**coordination** plane, the refs that say who holds what, and losing a ref
there loses a fact nothing else carries. Separately, every verb that reads the
corpus may write a **disposable** one: a SQLite index beside the files, which
stores a content hash per file and reindexes whatever diverged when it is opened.
That is why an entity edited by hand or arrived through `git checkout` shows up
on the next read with no reindex command to forget. Deleting that index is always
safe, and it is never the source of truth. But it does mean a "read" verb
touches the disk, which is worth knowing before you point twenty pollers at one
working tree.

It is also one of the two verbs that walk git history, `review` being the other
and sharing the same inspection, to say where a dead scope went. That makes both
of them slower than a read, and it is a second reason not to put either on a
timer. Only `check` prunes, so only `check` writes; but neither is a poll.

What a finding means, fault or signal, is [Reading ank check](check.md). Under
`--json` each one carries its level, its kind, its subject and its message. The
kind is one stable word per rule, the word `ank check --kind` takes. Each one
also carries `owed`, whether a reader has anything to do about it, and
`--json` lists every finding, owed or not, where the human listing prints the
owed ones and counts the rest; `unowed` is that count:

<!-- replay state -->

    $ ank check --json
    {"contract":1,"faults":0,"signals":4,"unowed":1,"tasks":1,"adr":1,"hot_files":6,"plane_bytes":186,"pruned":[],"findings":[{"level":"signal","kind":"read-by-no-human","subject":"ADR-57715ae64348","message":"written by an agent and read by no human","note":[],"charge":[],"owed":true},{"level":"signal","kind":"read-by-no-human","subject":"TASK-6da126c832be","message":"written by an agent and read by no human","note":[],"charge":[],"owed":true},{"level":"signal","kind":"default-branch-unknown","subject":"coordination","message":"default branch indeterminable, completion refs neither pruned nor judged and log entries not compared against it (ank config default_branch <name>)","note":[],"charge":[],"owed":true},{"level":"signal","kind":"no-signers","subject":"signers","message":"no ratification key declared: permissions are advisory, not enforced (§8)","note":[],"charge":[],"owed":false}]}

## The conformance suite is offered to you

Two sets of fixtures in this repository are yours to reuse. The first says so in
its own header ("any third-party tool that claims to read or write the format
can reuse the `tests/golden/` directory") and the second is offered here, which
is the only place it is said:

- **`crates/ank-core/tests/golden/`**: the file format. Valid files that must
  round-trip byte for byte in canonical form, and invalid ones with the error
  each must produce. If you are writing a parser in another language, this is
  what tells you it is right, and [the file format](format.md) is what it is checking
  against.
- **`crates/ank-cli/tests/golden-json/`**: the machine surface. One fixture per
  document the CLI returns, captured from the process rather than from a
  function, so what they pin is what leaves the binary. If you are writing a
  client, these are the exact bytes to write it against.

Both are plain files in a public repository. Copy them into your own suite; a
shape that changes here without its fixture changing is a failing test on our
side, which is what makes them worth copying.

## An agent harness calls `ank hooks`

For an agent harness the binary is also the hook handler (ADR-43cbb20dcbf1).
`ank hooks install <agent>` writes into that agent's user-level settings the
entries that call `ank hooks run <agent> <event>`, and nothing beside them: no
script file, so there is nothing to keep in step but the binary. Claude Code is
the agent this version installs for, `generic` is the protocol any other harness
wires by hand (below), and `ank help hooks` is the whole verb.

**Install and remove.** Claude Code's file is `settings.json` in
`CLAUDE_CONFIG_DIR`, or in `.claude` under the home directory when that is unset
or empty. Install adds one `SessionStart` entry and one `PreToolUse` entry
matched to the file tools (`Read`, `Write`, `Edit`, `MultiEdit`,
`NotebookEdit`, `Glob`, `Grep`) and to `Bash`, each running the binary that
installed it by its absolute path. An entry an earlier install matched to the
file tools alone has its matcher moved in place. A second install changes
nothing:

<!-- replay hooks CLAUDE_CONFIG_DIR=/home/me/.claude dir=/home/me/.claude ANK_AGENT=tool/1.0
$ printf '{\n  "theme": "dark"\n}\n' > /home/me/.claude/settings.json
-->

    $ ank hooks install claude
    installed claude hooks (SessionStart, PreToolUse) in /home/me/.claude/settings.json
    $ ank hooks install claude
    claude hooks already installed in /home/me/.claude/settings.json
    $ grep -o 'hooks run claude [a-z-]*' /home/me/.claude/settings.json
    hooks run claude session-start
    hooks run claude pre-tool-use

The file is somebody else's, so it is edited and never rewritten: every byte
install did not add stays where it was, and `remove` takes out exactly what
install wrote, giving the file back as install found it:

<!-- replay hooks -->

    $ ank hooks remove claude
    removed claude hooks (SessionStart, PreToolUse) from /home/me/.claude/settings.json
    $ cat /home/me/.claude/settings.json
    {
      "theme": "dark"
    }

**What runs.** The harness hands `run` its event as a JSON payload on stdin,
and what `run` prints is the harness's own format, which is why it refuses
`--json`. At session start it serves the agent `ank status` and a pointer to
the contract. Before a file tool it applies two guards, each a key of
[`.ank/config.yml`](config-keys.md) set with `ank config`:

- **`guard.corpus`, `deny` or `off`, default `deny`.** A file tool aimed under
  the corpus directory is refused, naming the verbs that read it instead.
- **`guard.edit`, `off`, `warn` or `claim`, default `warn`.** An edit no live
  claim of the identity covers is let through with a message naming the path
  under `warn`, and refused under `claim`. A tool that only reads is not an
  edit, at any level.

In a corpus where `tool/1.0` holds a task scoped `src/**`, with the payload
reduced to the fields the guards read (the harness also sends its `cwd`, which
`run` resolves a relative path against):

<!-- replay hooks
$ ank init
$ mkdir src docs && echo 'fn main() {}' > src/main.rs
$ ank new task --title "The parser" --scope "src/**" --criteria "c" --no-verify
created TASK-5d1c0e7a9b42 The parser
$ ank claim TASK-5d1c
claimed TASK-5d1c0e7a9b42 the-parser -> HEAD
-->

    $ echo '{"tool_name":"Read","tool_input":{"file_path":".ank/config.yml"}}' | ank hooks run claude pre-tool-use
    {"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":".ank/config.yml is under the corpus directory, which is reached through the ank CLI and never by opening its files: `ank show <id>` prints an entity whole, `ank find <query>` lists, `ank context <path>` serves what binds a perimeter."}}
    $ echo '{"tool_name":"Edit","tool_input":{"file_path":"src/main.rs"}}' | ank hooks run claude pre-tool-use; echo "exit $?"
    exit 0
    $ echo '{"tool_name":"Edit","tool_input":{"file_path":"docs/page.md"}}' | ank hooks run claude pre-tool-use
    {"systemMessage":"no live claim of tool/1.0 covers docs/page.md: `ank context docs/page.md` names what binds it and what is claimable, and `ank claim <id>` takes the task.","hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":"no live claim of tool/1.0 covers docs/page.md: `ank context docs/page.md` names what binds it and what is claimable, and `ank claim <id>` takes the task."}}

The edit inside the claim gets no output at all, only the exit code, which the
harness reads as nothing to say.

**The launch environment only tightens.** `ANK_GUARD_CORPUS` and
`ANK_GUARD_EDIT`, set by whoever launches the agent, may raise the level the
corpus declares and never lower it. A looser value, or one that is not a level,
is ignored, and `run` says so in its message:

<!-- replay hooks -->

    $ echo '{"tool_name":"Edit","tool_input":{"file_path":"docs/page.md"}}' | ANK_GUARD_EDIT=claim ank hooks run claude pre-tool-use
    {"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"guard.edit is claim, and no live claim of tool/1.0 covers docs/page.md: `ank context docs/page.md` names the task that does, and `ank claim <id>` takes it."}}
    $ ank config guard.edit claim
    guard.edit warn (default) -> claim
    $ echo '{"tool_name":"Edit","tool_input":{"file_path":"docs/page.md"}}' | ANK_GUARD_EDIT=off ank hooks run claude pre-tool-use
    {"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"guard.edit is claim, and no live claim of tool/1.0 covers docs/page.md: `ank context docs/page.md` names the task that does, and `ank claim <id>` takes it. ANK_GUARD_EDIT=off was ignored: .ank/config.yml declares guard.edit claim, and the launch environment may tighten it, never loosen it."}}

So an orchestrator that launches its workers with `ANK_GUARD_EDIT=claim` holds
them to their claims whatever the corpus declares, and a corpus that declares
`claim` cannot be loosened by a launch. Both variables are in [the environment
reference](environment.md).

**`status` says what is in force.** `ank hooks status` lists every agent
install knows, whether its entries are in that agent's settings, the binary
they call and whether it is the one answering, then each guard as the corpus
declares it and as it runs once the launch environment is applied, naming a
value it ignored. It only reads, and outside a corpus it lists the agents and
says guards apply inside one. Here the entries were removed above, and the
launch tightens `guard.edit` (the line naming the corpus directory is left
out):

<!-- replay hooks -->

    $ ANK_GUARD_EDIT=claim ank hooks status | grep -v '^corpus '
    claude not installed in /home/me/.claude/settings.json
    generic is wired by hand: point a harness's own hook at `ank hooks run generic <event>`
    guard.corpus deny, declared deny
    guard.edit claim, declared claim, ANK_GUARD_EDIT=claim

`--json` carries the same facts, with `installed`, `binary` and `current` per
agent and `declared`, `in_force`, `set` and `ignored` per guard.

**A third guard reads shell calls.** Under `permissions.enforce deny`, a `Bash`
call whose command runs an ank verb the identity's role forbids is refused,
naming the role, the entry of `.ank/config.yml` that forbids the act, and the
command, which is a human's to run. The two file guards ignore a shell call.
The command is split on `&&`, `||`, `;`, `|`, `&` and newlines; each part whose
program is `ank`, by any path and after `NAME=value` prefixes or `env`, is read
as the verb would read it. A command that runs ank through another program,
`sh -c` or `xargs` among them, is let through, and the verb then warns as it
does under `warn`. The identity judged is the session's `ANK_AGENT`, whatever
the command itself exports. `ANK_PERMISSIONS_ENFORCE` tightens the declared
level the way the two guard variables do. With `tool/1.0` mapped to `human` by
`init`, and a worker that nothing maps, so an `agent`:

<!-- replay hooks -->

    $ ank config permissions.enforce deny
    permissions.enforce warn -> deny
    $ echo '{"tool_name":"Bash","tool_input":{"command":"ank accept ADR-06d29e727d24"}}' | ANK_AGENT=claude-code/worker ank hooks run claude pre-tool-use
    {"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"permissions.enforce is deny, and role 'agent' of claude-code/worker forbids adr:accept (roles.agent.cannot lists it): `ank accept ADR-06d29e727d24` is a human's to run, from their own terminal under an identity whose role allows it."}}
    $ echo '{"tool_name":"Bash","tool_input":{"command":"ank context src"}}' | ANK_AGENT=claude-code/worker ank hooks run claude pre-tool-use; echo "exit $?"
    exit 0

A command that runs no ank is answered before any corpus is read, and starts
no process.

**Fail-open.** A hook that blocks the harness on its own error is worse than no
hook, so `run` never does. Outside a corpus it is silent and exits 0, and a
payload it cannot read, or an error of its own, lets the tool call through:

<!-- replay hooks dir=/srv/plain -->

    $ echo 'not a payload' | ank hooks run claude pre-tool-use; echo "exit $?"
    exit 0
    $ cd /srv/plain && echo '{"tool_name":"Read","tool_input":{"file_path":".ank/config.yml"}}' | ank hooks run claude pre-tool-use; echo "exit $?"
    exit 0

**Any other harness wires `generic`.** Every agent `run` handles is a
translation onto one protocol (ADR-b108b24202ed), and `ank hooks run generic
<event>` reads and writes that protocol unchanged, so a harness with any hook
that can run a command and read its stdout gets the same guards. There is no
settings file to write, so `ank hooks install generic` and `ank hooks remove
generic` refuse: you add the entry to the harness's own hook configuration by
hand, one for `session-start` and one for `pre-tool-use`.

On stdin, one JSON object:

- **`event`**, `session-start` or `pre-tool-use`, optional; when present it
  has to name the event `run` was called with.
- **`tool`**, for `pre-tool-use`: `read`, `search`, `edit` or `shell`. Any
  tool but `shell` is confronted with `guard.corpus` for every path it
  reaches, and `edit` with `guard.edit` too.
- **`paths`**, an array of strings: the files a tool reads or writes, and the
  directory a search starts from, relative to `cwd` or absolute.
- **`command`**, for `shell`: the line it runs, read by the permissions guard.
- **`cwd`**, the session's directory; the process's own when it is absent or
  not absolute.

On stdout, one JSON object on one line, and always exit 0:

- **`{"decision":"allow"}`**, with a `message` for the agent when the guard
  has something to say and lets the call through anyway, as `guard.edit warn`
  does.
- **`{"decision":"deny","reason":...}`**: refuse the call, and show the agent
  the reason.
- **`{"decision":"context","text":...}`**: at session start, the text to serve
  the agent, `ank status` and the contract pointer.

Nothing on stdout means the same as allow, and is what `run` writes outside a
corpus, on input it cannot read, and on an error of its own. A path under
`.ank/` is denied with the reason shown for `claude` above, as its `reason`.
With the claim and the `guard.edit claim` above:

<!-- replay hooks -->

    $ echo '{"event":"pre-tool-use","tool":"edit","paths":["src/main.rs"]}' | ank hooks run generic pre-tool-use
    {"decision":"allow"}
    $ echo '{"event":"pre-tool-use","tool":"edit","paths":["docs/page.md"]}' | ank hooks run generic pre-tool-use
    {"decision":"deny","reason":"guard.edit is claim, and no live claim of tool/1.0 covers docs/page.md: `ank context docs/page.md` names the task that does, and `ank claim <id>` takes it."}
    $ ank hooks install generic; echo "exit $?"
    error[1]: generic is wired by hand: it is the hook protocol itself, with no settings file for hooks install to write; point the harness's own hook at `ank hooks run generic <event>`, as docs/integrating.md shows
      -> ank hooks run generic pre-tool-use
    exit 1

The protocol is documented and versioned like the `--json` contract. `claude`
is a translation onto it, and its bytes are the ones shown above: the guards
decide once, in the protocol, and each agent only translates.

## What binds and what does not

- **Bind to `--json`**, never to the human output. One line, stdout only, never
  coloured, and a refusal leaves stdout empty rather than putting a shape there
  your parser has to tell apart. Warnings split: the ones about the corpus are a
  `warnings` array inside that document, the ones about a ref that did not reach
  the remote are on stderr in both modes.
- **Bind to the exit code**, never to the wording of an error. The message and
  the hint are written for a person to read and may be improved; the code is
  the contract.
- **Bind to `ank help --json`** for what a verb accepts and returns, rather than
  to a list you maintain. A list maintained by hand is a list that will disagree,
  and the disagreement surfaces on your side, days later, as a bug you cannot see
  from there.
- **One corpus is addressed at a time**, by `--repo <path>` on the CLI and by
  the `corpus` argument over MCP, so a tool holding several addresses each on
  its own. One process may hold several; nothing merges them. Claims are per
  repository, and nothing merges the claim spaces of two clones, because
  `refs/ank/*` cannot carry such an arbitration.
- **Do not poll a verb that renews a claim.** `context` and `show` over the held
  task move the lease; `status` and `find` do not, and they are what a refresh
  is for.
- **Do not bind to `ank watch`**, and bind to `events.jsonl` only as
  [the watcher](watch.md#what-to-bind-to) says.
