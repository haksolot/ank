"""Tests of measure.py's pure parts and of its accounting. Run from the
repository root:

    python3 -m unittest discover -s bench/git-cost -t bench/git-cost

The directory's name is not an importable package, so the bench job's
discovery (`-s bench`) never reaches these, and nothing in CI runs measure.py.
"""

import os
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import measure  # noqa: E402

TRACE = (
    "18:01:02.000001 git.c:476               trace: built-in: git rev-parse "
    "--path-format=absolute --git-dir --git-common-dir --show-toplevel\n"
    "18:01:02.000002 git.c:476               trace: built-in: git version\n"
    "18:01:02.000003 run-command.c:659       trace: run_command: git-foo bar\n"
    "18:01:02.000004 git.c:750               trace: exec: git-foo bar\n"
    "18:01:02.000005 git.c:476               trace: built-in: git for-each-ref "
    "'--format=%(refname)%09%(objectname)' refs/ank/\n"
    "18:01:02.000006 git.c:476               trace: built-in: git rev-parse --verify --quiet 'main^{commit}'\n"
)


class TraceArgv(unittest.TestCase):
    def test_one_entry_per_built_in_and_exec_line(self):
        got = measure.trace_argv(TRACE)
        self.assertEqual(len(got), 5)  # run_command is the parent's, not a process
        self.assertEqual(got[1], ["version"])
        self.assertEqual(got[2], ["foo", "bar"])

    def test_quoted_words_come_back_unquoted(self):
        got = measure.trace_argv(TRACE)
        self.assertEqual(got[3], ["for-each-ref", "--format=%(refname)%09%(objectname)", "refs/ank/"])
        self.assertEqual(got[4][-1], "main^{commit}")

    def test_trace_line_quotes_as_git_does(self):
        self.assertEqual(
            measure.trace_line(["rev-parse", "--verify", "--quiet", "main^{commit}"]),
            "git rev-parse --verify --quiet 'main^{commit}'",
        )

    def test_empty_trace_is_no_process(self):
        self.assertEqual(measure.trace_argv(""), [])


class Questions(unittest.TestCase):
    def test_every_call_of_the_probed_verbs_has_a_question(self):
        for args in measure.trace_argv(TRACE):
            if args[0] != "foo":
                self.assertNotEqual(measure.question_of(args), "?", args)

    def test_default_branch_is_named_and_a_sha_is_not_a_branch(self):
        self.assertIn("main", measure.question_of(["rev-parse", "--verify", "--quiet", "main^{commit}"]))
        sha = "9d0e984cfcdf5cd8c6ad33eb1688c036ac2e7c22"
        q = measure.question_of(["rev-parse", "--verify", "--quiet", sha + "^{commit}"])
        self.assertNotIn("default branch", q)

    def test_unknown_call_is_a_question_mark(self):
        self.assertEqual(measure.question_of(["frobnicate"]), "?")


class Pairing(unittest.TestCase):
    def test_pairs_in_order_and_version_spellings_match(self):
        argvs = [["rev-parse", "x"], ["version"], ["cat-file", "--batch"], ["cat-file", "--batch"]]
        records = [
            {"argv": ["--version"], "n": 1},
            {"argv": ["cat-file", "--batch"], "n": 2},
            {"argv": ["rev-parse", "x"], "n": 3},
            {"argv": ["cat-file", "--batch"], "n": 4},
        ]
        rows, left = measure.pair_records(argvs, records)
        self.assertEqual([r["n"] for _, r in rows], [3, 1, 2, 4])
        self.assertEqual(left, [])

    def test_a_call_only_one_pass_made_stays_apart(self):
        rows, left = measure.pair_records([["version"]], [{"argv": ["config", "-l"]}])
        self.assertEqual(rows, [(["version"], None)])
        self.assertEqual(left, [{"argv": ["config", "-l"]}])


class Stdin(unittest.TestCase):
    def test_object_ids_are_counted_by_namespace(self):
        kinds = measure.ref_kinds(
            "aaa refs/ank/claims/TASK-1\nbbb refs/ank/claims/TASK-2\nccc refs/ank/proof/TASK-1\n"
        )
        self.assertEqual(
            measure.stdin_summary("aaa\nbbb\nccc\n", kinds),
            "3 on stdin: 2 refs/ank/claims/*, 1 refs/ank/proof/*",
        )

    def test_other_lines_are_quoted_head_first(self):
        self.assertEqual(measure.stdin_summary("a\nb\nc\nd\n"), "4 on stdin: a, b, c +1")
        self.assertEqual(measure.stdin_summary(""), "")


class Accounting(unittest.TestCase):
    def test_proc_fields(self):
        self.assertEqual(
            measure.proc_fields("Name:\tgit\nVmHWM:\t    4724 kB\nVmRSS:\t 10 kB\n", {"VmHWM"}),
            {"VmHWM": 4724},
        )

    @unittest.skipUnless(sys.platform.startswith("linux"), "/proc and ptrace are Linux")
    def test_a_child_peak_is_its_own_not_its_parents(self):
        ballast = bytearray(200 * 1024 * 1024)  # noqa: F841 -- held while the child runs
        got = measure.run_accounted(["true"])
        self.assertEqual(got["exit"], 0)
        if got["hwm_kb"] is None:
            self.skipTest("ptrace refused here")
        self.assertLess(got["hwm_kb"], 50 * 1024)
        self.assertGreater(got["rchar"], 0)

    @unittest.skipUnless(sys.platform.startswith("linux"), "/proc and ptrace are Linux")
    def test_exit_code_and_signals_pass_through(self):
        got = measure.run_accounted(["sh", "-c", "sleep 0 & wait; exit 3"])
        self.assertEqual(got["exit"], 3)

    @unittest.skipUnless(sys.platform.startswith("linux"), "the shim's accounting is Linux")
    def test_the_shim_records_argv_stdin_and_exit(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            measure.write_shim(d, sys.executable)
            record = os.path.join(d, "record")
            env = dict(os.environ, BENCH_GIT_REAL="/bin/cat", BENCH_GIT_RECORD=record)
            out = subprocess.run(
                [os.path.join(d, "git"), "-"], input=b"one\ntwo\n", env=env, capture_output=True
            )
            self.assertEqual(out.returncode, 0)
            self.assertEqual(out.stdout, b"one\ntwo\n")
            import json

            with open(record) as f:
                rec = json.loads(f.read())
            self.assertEqual(rec["argv"], ["-"])
            self.assertEqual(rec["stdin"], "one\ntwo\n")
            self.assertEqual(rec["exit"], 0)


if __name__ == "__main__":
    unittest.main()
