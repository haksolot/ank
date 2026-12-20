# What `ank done` costs per verifier

`measure.py` measures, on any repository that uses ank, what each declared
verifier costs under `ank verify` and `ank done`, cold and warm, and why each
run was not reused. It learns every verifier from that repository's
`.ank/config.yml` and names none itself.

    python3 bench/verifier-cost/measure.py [<repo>] --workdir <dir> > <dir>/run.out

`<repo>` defaults to this repository; `<dir>` is yours to name, on disk, never
under `/tmp`: the script clones there, builds there (one empty build directory
per worktree), and points every child's `TMPDIR` at `<dir>/tmp`. The clone and
its worktrees are removed at the end unless `--keep`; the table stays, as
`<dir>/<label>.tsv`, beside what ank printed at each step,
`<dir>/<label>-<n>.out`, and every verifier's own output, hard-linked while it
ran, under `<dir>/kept/<label>-<n>/`.

The eight steps, the columns and the reasons are described at the top of
`measure.py`. Counts are the measure: rustc processes through a counting
`RUSTC_WRAPPER`, git processes through `GIT_TRACE` at an absolute path. Seconds
are what ank printed for each verifier, and the step's wall as the script
measured it around ank, for ratios on one machine only.

To weigh a narrower `inputs` for one verifier, run the steps again with it
replaced in the clone and compare against the first table:

    python3 bench/verifier-cost/measure.py --workdir <dir2> --label narrow \
        --steps 3,7,8 --set-inputs '<name>=<glob>,<glob>' --compare <dir>/run.tsv

Step 7 is there as step 8's precondition. The script calls no forge API: CI
times belong to whoever reads them.

Its tests: `python3 -m unittest discover -s bench/verifier-cost`.
