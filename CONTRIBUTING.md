# Contributing to ank

The contribution model of this repository is ank itself. The development plan
lives in `.ank/`, work is taken with `ank claim` and finished with `ank done`,
and the rules that bind a change are ratified ADRs served by `ank context`. This
file points at them; it deliberately does not restate them, because a second,
looser copy of a rule is how the two drift apart.

Everything a contributor needs beyond the two sections below is on the
documentation site, under **Maintaining**:

- [Project conventions](https://haksolot.github.io/ank/conventions.html): working
  the loop here, changing the format, documentation, testing, English only, style
- [CI jobs and required checks](https://haksolot.github.io/ank/ci-jobs.html): the
  six checks `main` requires, and what every workflow does
- [Ratifying and archiving](https://haksolot.github.io/ank/ratifying.html): the
  one command that ratifies, the recipe for `ank archive` on a protected `main`,
  and the older anchors the merge-commit rule still protects
- [Releasing](https://haksolot.github.io/ank/releasing.html),
  [the MSRV](https://haksolot.github.io/ank/msrv.html),
  [signing keys](https://haksolot.github.io/ank/signing.html) and
  [re-recording the demo](https://haksolot.github.io/ank/demo.html)

If you have never run the tool, start with [the
quickstart](https://haksolot.github.io/ank/quickstart.html). The normative answer
to anything is in [the specification](https://haksolot.github.io/ank/specification.html).

## The three gates

`ci.yml` runs these on Linux, macOS and Windows, and they are the three to run
locally before opening a pull request -- the same commands in both places:

```
cargo fmt --check
cargo nextest run --workspace
cargo run -q --bin ank -- check
```

Beside [rustup](https://rustup.rs), the one tool to install is
[mise](https://mise.jdx.dev). rustup reads `rust-toolchain.toml`, which pins the
exact Rust; mise reads `mise.toml`, which pins everything else the repository
runs -- [cargo-nextest](https://nexte.st), under which the suite runs, mdBook
and node -- each locked by checksum in `mise.lock`. Once mise is installed:

```
mise install --locked
```

`mise run test`, `mise run check` and `mise run ank:refresh` are the suite, the
first and third gates, and a rebuild of the `ank` on your PATH, replaced by a
rename so that a running copy is never written over. `mise run test` writes its
temporary files to `${XDG_CACHE_HOME:-$HOME/.cache}/ank-test`, created if
absent: outside the repository and any cargo target directory, which the suite
cannot run under, and on disk where `/tmp` may be a tmpfs. It is safe to empty
whenever no suite is running.

What only your machine needs goes in `mise.local.toml`, which git ignores. For
example, when your signing key is passphrase-protected and no agent holds it,
the suite's signing tests need a git config that keeps your credentials and
turns signing off:

```toml
# mise.local.toml
[env]
GIT_CONFIG_GLOBAL = "{{config_root}}/target/nosign.gitconfig"
```

```
# target/nosign.gitconfig
[include]
    path = ~/.gitconfig
[commit]
    gpgsign = false
[tag]
    gpgsign = false
[user]
    signingkey =
```

The empty `signingkey` is needed: `ank accept` signs whenever one is set,
whatever `gpgsign` says.

The third is the same line as the `check-repo` verifier in `.ank/config.yml`, on
purpose: a CI that validated `.ank/` differently from `ank done` would let a
corpus pass one and fail the other. Exit 8 means findings, and findings are a
failure.

They are three of the six checks `main` requires; the other three, and the one
script worth running by hand before a version bump, are in [CI jobs and required
checks](https://haksolot.github.io/ank/ci-jobs.html).

## Working from a fork

Claims are git refs under `refs/ank/claims/*`, and `ank claim` pushes one to
the remote that arbitrates them before it counts as taken. A clone of this
repository has no push access to `refs/ank/*` unless you are a maintainer.

**From such a clone, `ank claim` exits 9 and leaves no claim, local or remote.**
The remote's refusal is a refusal, never a local win: ADR-aaee5307b34c makes a
refused claim exit 9 with the remote's reason printed verbatim, and
ADR-92bb0266b376 treats the same way a push refused before it reached the
remote at all, which is what GitHub answers a clone with no write permission;
the error then names the `git push --dry-run` that shows why. Nothing is left
behind: no ref under `refs/ank/`, no edit to the task file, and `ank status`
says `no claim`. With no claim, `ank log <id> <message>` and `ank done` exit 6.
`ank context`, `ank show`, `ank find` and `ank check` need no claim and work as
for anyone.

The road from a task to a merged pull request is therefore this one:

1. Pick an open task, `ank find --status open`, and read it whole with `ank
   show <id>`.
2. Say which task you are taking, in its issue or in a draft pull request,
   before you start: that is the claim upstream can see.
3. Branch in your fork, run `ank context <path>` on what you will touch, do the
   work, and run the three gates above.
4. Open the pull request with the task id in its title or body, and leave the
   task file alone: its status is not yours to write by hand.
5. Once it is merged, a maintainer claims the task and closes it with `ank done`
   in a pull request of their own, as TASK-a352f4e8c32b was closed after #808.

**A remote named `ank` pointed at your own fork gives you a working claim, and
nobody else sees it.** ADR-b6fe84504ff2 sends every read and write of
`refs/ank/claims/*` to a remote with that name, and keeps everything else on
`origin`. After `git remote add ank <your fork>`, `ank claim` exits 0 and its
ref lands on your fork, never on `origin`; `ank status` names `ank` as the
coordination remote; `ank log` and `ank done` work, and `done` runs the task's
verifiers in your tree and moves the task file to `done`, which your pull
request then carries. Upstream, `ank check` accepts that merge with signals and
no fault. What it does not give you is coordination: the claim lives where only
readers of your fork look, so it prevents nobody upstream from taking the same
task, and step 2 still applies.

## Reporting

A suspected vulnerability goes to [private advisory
reporting](https://github.com/haksolot/ank/security/advisories/new), never to a
public issue; [SECURITY.md](SECURITY.md) says what is in scope. Anything else is
an issue, and the forms ask for the exact command, its exit code, `ank
--version` and `git --version`. Participation is governed by the [Code of
Conduct](CODE_OF_CONDUCT.md).
