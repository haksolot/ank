# Running ank in CI

Read this part before the recipes, because the recipes are the easy half. The
whole integration surface is two things: **an exit code, and `--json`**. Learn
those and you can write the pipeline for a CI system nobody here has heard of.

`ank check` is the verb a pipeline runs, and it has three answers a pipeline
routes on: **0** for a healthy corpus, signals included; **8** for findings,
which is the failure a pipeline exists to catch; and **9** for the environment
rather than the corpus -- git too old, `sh` missing, the default branch
indeterminable. A pipeline that collapses 9 into "the check failed" sends
somebody to fix sound work. What the levels mean is [Reading ank
check](check.md).

`--json` is opt-in on every verb and is what you parse. It carries no colour and
no layout, and it stays byte-for-byte what your parser already reads.

That is the contract. Everything below is the CI system's own syntax around it.

## Check out the whole history

On GitHub that is one line. `ank check` walks history: it reads the ratification
commit that anchors a constraint frozen before ADR-5e47007a75be, and it asks
where a scope that matches nothing went, a rename or a deletion. `actions/checkout` fetches one commit by
default, and a corpus read from one commit does not report itself unreadable --
it reports itself unverified, at exit 0. Measured on this repository at
8310e75: a `--depth 1` clone answers
`check: ok — 440 tasks, 61 adr, 728 signal(s)` where the full clone of the
same commit answers 663, and 71 of those extra signals read
`ratified, but no ratification commit is reachable: the freeze cannot be verified`,
each noting that `the history here is shallow, so where it went cannot be
verified (git fetch --unshallow)`. Green, and every frozen constraint
unchecked, which is a worse failure than the red it replaces:

    - uses: actions/checkout@v5
      with:
        fetch-depth: 0

Every host spells the depth its own way, and the thing to carry across is the
property rather than the key: `check` needs the history that reaches the
ratification commits, and a shallow checkout is silent about what it could not
read.

## Fetch refs/ank/* before check

A ratification made since ADR-5e47007a75be is not a commit but a tag object at
`refs/ank/ratify/<id>`, and no host's checkout fetches `refs/ank/*`. Read
without the ref, such a decision falls back to its file: `check` cannot verify
it, which is a signal at exit 0, and the same green-and-unchecked failure as a
shallow clone. `check` adds the refspec and fetches once in a clone that lacks
it, but a fetch that fails there is not an error, so a pipeline fetches the refs
itself and lets a failure fail the step:

    - name: the refs ank reads
      run: git fetch origin '+refs/ank/*:refs/ank/*'

One direction and read-only, so it runs on every event: a pull request from a
fork fetches from `origin`, the repository the pull request targets, and
verifies its ratifications the same way as one from a branch there. A refspec
matching nothing succeeds, so a corpus with no refs yet passes through
untouched.

## Check a sibling repository out

A decision can bind two repositories ([Several repositories](peers.md)). On a
laptop without the sibling checkout, `check` answers without it: the peer that
cannot be read is a signal, at exit 0. A pipeline expects the sibling, so it
checks it out beside the repository, at the path `peers.<name>` declares, and
runs `check --peers`, which makes a declared peer that cannot be read a fault at
exit 8. ank itself clones nothing (ADR-96fe1f9d619a), so the checkout is the
pipeline's step:

    - uses: actions/checkout@v5
      with:
        fetch-depth: 0
        path: web
    - uses: actions/checkout@v5
      with:
        repository: example/api
        fetch-depth: 0
        path: api
    - name: ank check --peers
      working-directory: web
      run: ank check --peers

<!-- replay sibling dir=/work ANK_AGENT=process:ci
$ mkdir -p /work/api /work/web
$ cd /work/api && git init -q -b main && ank init && ank config default_branch main && ank config peers.web ../web && git add -A && git commit -q -m api
$ cd /work/web && git init -q -b main && ank init && ank config default_branch main && ank config peers.api ../api && git add -A && git commit -q -m web
$ mv /work/api /work/api.elsewhere
-->

Without the sibling, plain `check` stays green and `--peers` turns red, naming
the peer, the path it was looked for at, and the override for a layout that
differs:

<!-- replay sibling -->

    $ cd /work/web && ank check; echo "exit $?"
    signal: peers.api: peer 'api' at ../api is not a corpus, answered without it (ank config --user peers.98204934184e14045a2158a2bd0f23586745d560.api <path>)
    1 signal(s) owe nothing: settled work, and no command clears them (ank check --all lists them)
    check: ok — 0 tasks, 0 adr, 1 signal(s)
    exit 0
    $ cd /work/web && ank check --peers; echo "exit $?"
    error: peers.api: peer 'api' at ../api is not a corpus, answered without it (ank config --user peers.98204934184e14045a2158a2bd0f23586745d560.api <path>)
    1 signal(s) owe nothing: settled work, and no command clears them (ank check --all lists them)
    check: 1 fault(s) — 0 tasks, 0 adr, 0 signal(s)
    exit 8

With the sibling checked out beside it, `check --peers` answers as `check`
does:

<!-- replay sibling -->

    $ git clone -q /work/api.elsewhere /work/api
    $ cd /work/web && ank check --peers; echo "exit $?"
    1 signal(s) owe nothing: settled work, and no command clears them (ank check --all lists them)
    check: ok — 0 tasks, 0 adr, 0 signal(s)
    exit 0

`--peers` asks for the sibling to be readable, and only that: an edge naming a
task the sibling has yet to merge stays what `check` already says it is
(ADR-09b985a5627e).

## The recipes

**A bare shell**, which is the recipe the other two wrap:

    #!/bin/sh
    code=0
    ank check || code=$?
    case $code in
      0) ;;
      8) echo "ank check: findings, see above" >&2; exit 1 ;;
      9) echo "ank check: environment unavailable, not a corpus failure" >&2; exit 2 ;;
      *) echo "ank check: unexpected exit $code" >&2; exit 1 ;;
    esac

**GitHub Actions:**

    - name: ank check
      run: |
        code=0
        ank check || code=$?
        case $code in
          0) ;;
          8) exit 1 ;;
          9) echo "::notice::ank could not run: environment"; exit 2 ;;
          *) exit 1 ;;
        esac

**GitLab CI:**

    ank:check:
      script:
        - |
          code=0
          ank check || code=$?
          case $code in
            0) ;;
            8) exit 1 ;;
            9) echo "ank could not run: environment"; exit 2 ;;
            *) exit 1 ;;
          esac

Three vendors, one contract, and the third one is a shell script in a YAML file
like the other two.

`ank check || code=$?` and never a bare `ank check` followed by `case $?`: a
GitHub Actions `run:` block is `bash -e`, so the bare form aborts the step on
exit 8 and the routing you wrote is never reached. The `|| code=$?` form is what
survives `set -e`, which is why it is in all three rather than in the one that
needs it.

**There is no `--format github`, and there never will be.** Annotations,
folding markers and job summaries are one vendor's protocol, and putting them in
the binary would couple the tool to a company. A pipeline that wants annotations
pipes `--json` into whatever produces them, which is exactly the arrangement
that lets the fourth vendor work without anybody shipping a release for it.

## Anchoring a run

`done` records what ran on the machine that ran it. That is a local claim, and a
pipeline can anchor the same task to a run anybody can re-read
([Proof and verifiers](proof.md#what-a-proof-is-worth) says why that is worth
more):

    ank attest <id> --proof test:<run-id> --detached

`--detached` writes the proof to `refs/ank/proof/<id>` and touches no file, so
the pipeline produces **no commit**: it needs no write access to the branch and
cannot race the merge. It is still a write to the remote, though, and on GitHub
that is a permission: the job that attests raises it, to the one thing it
writes, and every other job keeps `contents: read`.

    permissions:
      contents: write

**Which ids.** `check` is the work list, and nothing diffs `.ank/` to build it.
A finished task with no external anchor carries the signal
`done with no test proof: nothing external anchors it`, so the ids are the
subjects of that finding and `--json` is what a pipeline reads them out of:

    ids=$(ank check --json | jq -r '
      .findings[]
      | select(.message | startswith("done with no test proof"))
      | .subject')

**Fetch the proofs already written first**, before that `check` runs.
`actions/checkout` fetches history and not `refs/ank/*`, so a job that skips
this reads a corpus in which nothing is anchored and re-attests every finished
task, on every push, forever. Measured on run 33285805350: 199 ids listed and
336 seconds spent pushing refs that were already there, against 16 genuinely
unproved in a clone that carries them.

    git fetch origin '+refs/ank/proof/*:refs/ank/proof/*'

One direction and read-only. A refspec matching nothing succeeds, so a
corpus with no proofs yet passes through untouched.

**Run it on the default branch and on a push, and nowhere else.** The signal is
gated on the task appearing done on the default branch, so on a feature branch
straight after `done` there is nothing to anchor and this job would build for
two minutes to be told so. A `pull_request` event runs on a merge commit no
branch carries, and a fork's token cannot push a ref at all, which would fail
the job for a reason about the event rather than about the corpus:

    if: >-
      github.event_name == 'push' &&
      github.ref == format('refs/heads/{0}', github.event.repository.default_branch)

The identity doing the attesting is typed like any other, and a pipeline is
`process:` ([Claims and identity](claims.md#one-identity-per-session)):

    env:
      ANK_AGENT: process:github-actions

The proof is a ref, so it has to reach the remote to be worth anything, and
because the ref is the whole of what this verb produces, a push that did not
land is a failure and not a warning: `attest --detached` exits **9** and names
the push to run. Nothing special is needed to notice it, which is the point:

    ank attest "$id" --proof "test:$RUN_ID" --detached

`--json` still reports `"pushed"`, so an integration that prefers to read the
flag reads the same fact. What it must not do is read the flag *instead* of the
code, because the two now say the same thing.

Attest on every run without worrying about the ref: it grows with facts and
never with runs. A fact is a proof type, the criteria hash it was attested
against and the identity attesting it, and a second run of the same fact
replaces the first, so `show` lists the latest run. A corpus whose proof refs
were written before that rule carries one entry per run, and `check` names each
such ref with the command that rewrites it, one ref by name:

    ank attest <id> --compact --detached

It keeps one entry per fact, adds nothing and pushes that one ref. Never push
`refs/ank/*` with a wildcard to do the same: from a worktree, that force-reverts
the attestations a pipeline wrote.

This repository's own pipeline does all of the above in its `attest` job, and
[CI jobs and required checks](ci-jobs.md) maps it.

Two of its jobs skip some pull requests. `bench / ubuntu-latest`, the agent
bench's own tests, runs on a push to `main` only, so a red bench shows on the
run of `main` that follows the merge, and only someone who watches that run
sees it. `install.yml` skips a pull request whose changes all sit under
`.ank/`, and runs on every other pull request and on every push to `main`.
Neither job is one of the checks the ruleset requires, so a pull request that
skips them can still merge.
