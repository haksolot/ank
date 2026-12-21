<!-- The section between the BEGIN and END markers is generated from crates/ank-contract/src/env.rs; the rest is written by hand.
     Regenerate: cargo run -q -p ank-contract --bin environment -- docs/environment.md -->

# Environment variables

Every variable the binary reads, and what it changes. None of them is required:
with the environment empty but for `PATH`, every verb works, and the variables
below adjust who is acting, where a file is found, and how output looks.

<!-- BEGIN environment -->
<!-- Generated from crates/ank-contract/src/env.rs; do not edit between the markers. -->

## Every variable

| Variable | Read by | What it changes |
|---|---|---|
| `ANK_AGENT` | every verb, and `ank mcp` | the identity this session acts as: who holds a claim, who wrote an entity, who ran `done`. Unset or blank, `<user>@<hostname>`, and `ank mcp` writes under `ank-mcp/<version>` |
| `USERNAME` | every verb, with `ANK_AGENT` unset | the `<user>` of the fallback identity; the first of `USERNAME`, `USER`, `LOGNAME` set and not blank wins, and none gives `unknown` |
| `USER` | every verb, with `ANK_AGENT` unset | the `<user>` of the fallback identity, when `USERNAME` gives none |
| `LOGNAME` | every verb, with `ANK_AGENT` unset | the `<user>` of the fallback identity, when `USERNAME` and `USER` give none |
| `COMPUTERNAME` | every verb, with `ANK_AGENT` unset | the `<hostname>` of the fallback identity, cut at its first dot and lowercased; the first of `COMPUTERNAME`, `HOSTNAME` set wins, and none asks the `hostname` program, then says `localhost` |
| `HOSTNAME` | every verb, with `ANK_AGENT` unset | the `<hostname>` of the fallback identity, when `COMPUTERNAME` gives none |
| `ANK_UPDATE_REPOSITORY` | `ank update` | the repository release tags are read from, in place of `https://github.com/haksolot/ank`; empty counts as unset |
| `NO_COLOR` | every verb at a terminal | set and not empty, takes the colour and nothing else; the empty value is not an opt-out |
| `TERM` | every verb at a terminal | `dumb` takes the colour, as `NO_COLOR=1` does; on Windows, set at all, it says the console renders escape sequences |
| `WT_SESSION` | every verb at a Windows terminal | set, says the console renders escape sequences; with none of `WT_SESSION`, `TERM`, `TERM_PROGRAM`, `ConEmuANSI`, `ANSICON` set, the output is plain |
| `TERM_PROGRAM` | every verb at a Windows terminal | set, says the console renders escape sequences |
| `ConEmuANSI` | every verb at a Windows terminal | set, says the console renders escape sequences |
| `ANSICON` | every verb at a Windows terminal | set, says the console renders escape sequences |
| `EDITOR` | `ank edit` | the editor `ank edit <id>` opens when given no field to change; unset or blank, the verb refuses at exit 9 |
| `APPDATA` | `ank config --user`, `--repo`, `ank mcp`, `ank watch` | on Windows, the reader's configuration directory is `%APPDATA%\ank`; unset, a verb that needs it refuses at exit 9 |
| `XDG_CONFIG_HOME` | `ank config --user`, `--repo`, `ank mcp`, `ank watch` | elsewhere than Windows, the reader's configuration directory is `$XDG_CONFIG_HOME/ank`; empty counts as unset |
| `HOME` | `ank config --user`, `--repo`, `ank mcp`, `ank watch` | with `XDG_CONFIG_HOME` unset, the reader's configuration directory is `$HOME/.config/ank`; neither set, a verb that needs it refuses at exit 9 |
| `CLAUDE_CONFIG_DIR` | `ank hooks install claude`, `ank hooks remove claude` | the directory holding the `settings.json` the entries are written into and taken out of, as Claude Code reads it; unset or empty, `.claude` under the home directory, which is `HOME`, and the profile directory on Windows |
| `HC_TERMINAL_ID` | `ank skills ank` | set and not empty, says the session runs in a herdr-core terminal, and the contract names `ank-herdr` among the skills; unset or empty, it does not |
| `ANK_GUARD_CORPUS` | `ank hooks run claude pre-tool-use` | the level of `guard.corpus` for this session, `deny` or `off`, set by whoever launches the agent; it may tighten the level `.ank/config.yml` declares and never loosen it, so a looser or unknown value is ignored and the hook says so. Unset or empty, the declared level |
| `ANK_GUARD_EDIT` | `ank hooks run claude pre-tool-use` | the level of `guard.edit` for this session, `off`, `warn` or `claim`, set by whoever launches the agent; it may tighten the level `.ank/config.yml` declares and never loosen it, so a looser or unknown value is ignored and the hook says so. Unset or empty, the declared level |
| `ANK_PERMISSIONS_ENFORCE` | `ank hooks run claude pre-tool-use` | the level of `permissions.enforce` for this session, `off`, `warn` or `deny`, set by whoever launches the agent; under `deny` the hook refuses a shell call to an ank verb the identity's role forbids. It may only tighten the level `.ank/config.yml` declares, so a looser or unknown value is ignored and the hook says so. Unset or empty, the declared level |
| `ANK_WATCH_DECLARE` | `ank init`, `ank watch` | `off` stops both verbs adding the checkout they run in to `watch.yml`; unset or anything else, `init` declares a checkout that has a commit, and `watch` declares the checkout it is started in |
| `ANK_MCP_CALL_SECONDS` | `ank mcp` | how many seconds one tool call may run before the session ends it, with every process it started, and answers it as a refusal with code 4; unset, zero, or anything but a whole number, 3600. It must exceed the longest verifier timeout a `done` called through the session runs, or that `done` is ended before its verifiers are |
| `PATH` | `ank done`, `ank skills --install`, `ank update`, and every verb that asks git | where `sh` and `git`, `npx`, and `brew`, `scoop`, `powershell`, `pwsh` and `curl` are looked for; a program found on none of its directories is refused by name. The `git` it resolves to, by inode, size and mtime, keys the version kept in `<git dir>/ank/git-cache`; a relative directory before it, or no `PATH`, and the version is asked every time |
| `GIT_DIR` | every verb that asks git | set, even empty, git is told the repository's git directory and ank keeps no cache of git's version and directories: `<git dir>/ank/git-cache` is neither read nor written, and both are asked of git on every invocation; unset, they are kept there per repository and asked again when the git on `PATH` or the `.git` layout changes |
| `GIT_WORK_TREE` | every verb that asks git | set, even empty, git is told the work tree and ank keeps no cache of git's version and directories: `<git dir>/ank/git-cache` is neither read nor written, and both are asked of git on every invocation; unset, they are kept there per repository and asked again when the git on `PATH` or the `.git` layout changes |
| `GIT_COMMON_DIR` | every verb that asks git | set, even empty, git is told the common git directory and ank keeps no cache of git's version and directories: `<git dir>/ank/git-cache` is neither read nor written, and both are asked of git on every invocation; unset, they are kept there per repository and asked again when the git on `PATH` or the `.git` layout changes |
| `GIT_CEILING_DIRECTORIES` | every verb that asks git | set, even empty, git is told where git stops looking for a repository and ank keeps no cache of git's version and directories: `<git dir>/ank/git-cache` is neither read nor written, and both are asked of git on every invocation; unset, they are kept there per repository and asked again when the git on `PATH` or the `.git` layout changes |
| `PATHEXT` | `ank skills --install`, `ank update`, on Windows | the extensions tried on `PATH`, in its order, of `.COM`, `.EXE`, `.BAT`, `.CMD`; unset, those four |

The test suite sets these to observe the binary. They are not an interface, and a release may change or remove any of them without notice:

| Variable | Read by | What it changes |
|---|---|---|
| `ANK_WATCH_DECLARE_GATE` | `ank init`, `ank watch` | a directory where adding to `watch.yml` marks `<pid>.blocked` when another process holds the declaration, and `<pid>.read` once the file is read, then waits for `<pid>.go` before writing it back |
| `ANK_INDEX_BUSY_MS` | every verb that opens the index | how long, in milliseconds, a connection waits on an index another process holds locked; unset, five seconds |
| `ANK_INDEX_STEPS` | every verb that writes the index | a file the SQLite steps a refresh executed are written to |
| `ANK_INDEX_REFRESHED` | every verb that opens the index | a file every refresh appends what it hashed and reindexed to |
| `ANK_INDEX_ROWS` | every verb that reads the index | a file the number of entity rows a verb's queries returned is written to |
| `ANK_TRACE_READS` | every verb that reads the corpus | an absolute path every entity parse and every index opening appends a line to |
<!-- END environment -->

## `ANK_AGENT`

The identity this session acts as: who holds a claim, who wrote an entity, who
ran `done`. Unset, it falls back to `<user>@<hostname>`, which carries no actor
type and makes two sessions on one machine one agent. `ank status` says which
one is in force and where it came from:

<!-- replay env ANK_AGENT=claude-code/opus-5+docs
$ ank init
-->

    $ ank status
    branch main
    warning: no default branch, so completion refs are neither pruned nor judged (ank config default_branch <name>)
    identity claude-code/opus-5+docs (ANK_AGENT)
    no claim
    elsewhere no claim by another agent
    perimeter the whole repository, 0 constraint(s)
    queue 0 proposal(s), 0 finished elsewhere
    corpus 0 fault(s), 1 signal(s), 1 owing nothing

    > ank context

How to write one, and why a concurrent session needs its own, is [Claims and
identity](claims.md#one-identity-per-session). `ank mcp` writes under
`ank-mcp/<version>` unless this variable names another identity.

## `ANK_UPDATE_REPOSITORY`

Where releases are read from. `ank update` is the only verb that reads it,
because it is the only verb that asks the network anything (ADR-35a57bfe4cde).
It replaces `https://github.com/haksolot/ank` in the `git ls-remote --tags
--refs` the check makes, so a mirror, an internal clone or a fixture all serve.
Against a bare clone tagged `v0.9.0` and `v0.7.0`:

<!-- replay mirror dir=/srv/ank-mirror.git
$ git init -q --bare /srv/ank-mirror.git
$ r=/srv/ank-mirror.git && c=$(git -C $r commit-tree -m release "$(git -C $r hash-object -t tree -w --stdin </dev/null)") && git -C $r tag v999.0.0 $c && git -C $r tag v0.0.1 $c
-->

    $ ANK_UPDATE_REPOSITORY=/srv/ank-mirror.git ank update --check --json
    {"contract":1,"current":"0.8.0","latest":"0.9.0","newer":true}

A repository carrying no tag it can parse answers `"latest":null` and
`"newer":false`, and still exits 0. What `update` does with the answer is
[Install](install.md#updating).

## `NO_COLOR` and `TERM`

**`NO_COLOR` takes the colour and nothing else.** Colour is emitted only when
stdout is a terminal, so a pipe, a file and `--json` are plain already and the
variable changes nothing for a program reading them. It matters when a person
has the terminal: through a pseudo-terminal `ank status` came back 538 bytes
carrying 22 escape sequences, and `NO_COLOR=1` 448 bytes carrying none. The
empty value is deliberately not an opt-out -- `NO_COLOR=` is how a shell spells
"unset this for the child" -- and it measured 538 bytes and 22 sequences, exactly
as unset did. `TERM=dumb` is read the same way as `NO_COLOR=1`.

## `EDITOR`

What `ank edit <id>` opens when it is given no field to change. It is read by
that verb alone, and its absence is an environment to repair rather than a
failure of the work:

<!-- replay editor
$ ank init
$ ank new task --title "t" --scope "**" --no-verify
created TASK-b7004333d81f t
-->

    $ env -u EDITOR ank edit TASK-b700
    error[9]: EDITOR is not set, and there is no editor to open
      -> EDITOR=vi ank edit TASK-b7004333d81f

## Where the reader's configuration lives

Three files belong to the person running ank rather than to any repository:
`corpora.yml`, the corpora [the MCP server](mcp.md#several-repositories-one-server)
may reach; `watch.yml`, what [the watcher](watch.md) keeps warm; and
`events.jsonl`, the stream the watcher writes. They sit in one directory:
`%APPDATA%\ank` on Windows, and elsewhere `$XDG_CONFIG_HOME/ank`, falling back
to `$HOME/.config/ank`. `ank watch --where` prints the path it resolved: with
`XDG_CONFIG_HOME=/srv/cfg` it printed `/srv/cfg/ank/watch.yml`, and with that
variable unset and `HOME=/home/me`, `/home/me/.config/ank/watch.yml`.

With none of the three set, a verb that needs the directory refuses at exit 9
and names the variable to set.

## Variables ank sets for a verifier

The table above lists what ank reads. Four more names go the other way: `ank
done` and `ank verify` set them for every verifier run they start, and ank
itself reads none of them. `ANK_TASK` is the full id of the task the run
proves, `ANK_VERIFIER` the verifier's name, `ANK_SCOPE` the task's scope globs
one per line, and `ANK_BASE` the merge-base with the default branch. Under `ank
verify`, `ANK_TASK` and `ANK_SCOPE` are empty. A verifier may declare variables
of its own and choose what of your environment it receives, and [Proof and
verifiers](proof.md#what-a-run-is-given) says how.

## Variables that are not an interface

Three `ANK_` names appear in the source and in no table above. `ANK_COMMIT`,
`ANK_SKILL` and `ANK_RELEASED_SCHEMA` are read by the build, not at run time:
they are what `ank --version` and the schema warning print. The `ANK_INDEX_`
names and `ANK_TRACE_READS` are read at run time, which is why the table lists
them, but they exist for the test suite to observe the index and the reads, and
a release may change or remove any of them without notice.
