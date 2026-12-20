"""Tests of measure.py's pure parts. Run from the repository root:

    python3 -m unittest discover -s bench/index-cost -t bench/index-cost

The directory's name is not an importable package, so the bench job's
discovery (`-s bench`) never reaches these, and nothing in CI runs measure.py.
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import measure  # noqa: E402


class ParseRefreshed(unittest.TestCase):
    def test_sums_every_refresh_line(self):
        text = (
            "hashed=1 indexed=0 removed=0 unchanged=1153 unreadable=0\n"
            "hashed=2 indexed=3 removed=1 unchanged=4566 unreadable=1\n"
        )
        got = measure.parse_refreshed(text)
        self.assertEqual(got["refreshes"], 2)
        self.assertEqual(got["hashed"], 3)
        self.assertEqual(got["indexed"], 3)
        # every file the walk saw is hashed, unchanged or unreadable
        self.assertEqual(got["stated"], 1 + 1153 + 2 + 4566 + 1)

    def test_empty_trace_is_zero(self):
        got = measure.parse_refreshed("")
        self.assertEqual(got, {"refreshes": 0, "stated": 0, "hashed": 0, "indexed": 0})


class ParseTraceReads(unittest.TestCase):
    def test_counts_entity_parses_and_index_opens(self):
        text = (
            "index /r/.ank/index.db.16\n"
            "entity /r/.ank/entities/ADR-1.md\n"
            "entity /r/.ank/entities/ADR-1.md\n"
            "entity /r/.ank/archive/entities/LOG-2.md\n"
            "index /r/.ank/index.db.16\n"
        )
        got = measure.parse_trace_reads(text)
        self.assertEqual(got, {"parsed": 3, "distinct": 2, "opens": 2})


class CountGit(unittest.TestCase):
    def test_counts_builtin_and_exec_lines_only(self):
        text = (
            "18:03:08.006739 git.c:479               trace: built-in: git rev-parse --git-dir\n"
            "18:03:08.094959 run-command.c:659       trace: run_command: git-remote-https origin\n"
            "18:03:08.094990 exec-cmd.c:244          trace: exec: git-remote-https origin\n"
            "18:03:08.098039 git.c:479               trace: built-in: git symbolic-ref HEAD\n"
            "18:03:08.098100 trace.c:414             performance: 0.001 s: git command\n"
        )
        self.assertEqual(measure.count_git(text), 3)


class Fraction(unittest.TestCase):
    NAMES = [f"F{i:02}.md" for i in range(12)]

    def test_quarters_are_nested_and_spread(self):
        q = measure.select_fraction(self.NAMES, 1)
        h = measure.select_fraction(self.NAMES, 2)
        a = measure.select_fraction(self.NAMES, 4)
        self.assertEqual(len(q), 3)
        self.assertEqual(len(h), 6)
        self.assertEqual(a, sorted(self.NAMES))
        self.assertTrue(set(q) <= set(h) <= set(a))
        # spread over the sorted order, not its head
        self.assertGreater(max(q), "F06.md")

    def test_none_is_empty(self):
        self.assertEqual(measure.select_fraction(self.NAMES, 0), [])

    def test_order_of_input_does_not_matter(self):
        self.assertEqual(
            measure.select_fraction(list(reversed(self.NAMES)), 2),
            measure.select_fraction(self.NAMES, 2),
        )


class Slope(unittest.TestCase):
    def test_least_squares(self):
        self.assertAlmostEqual(measure.slope([1, 2, 3, 4], [3, 5, 7, 9]), 2.0)

    def test_flat(self):
        self.assertAlmostEqual(measure.slope([1000, 2000, 3000], [26, 26, 26]), 0.0)


class IoDelta(unittest.TestCase):
    def test_subtracts_the_empty_process(self):
        before = {"syscr": 10, "rchar": 100}
        after = {"syscr": 2010, "rchar": 90100}
        empty = {"syscr": 11, "rchar": 4000}
        self.assertEqual(
            measure.io_delta(before, after, empty), {"syscr": 1989, "rchar": 86000}
        )


if __name__ == "__main__":
    unittest.main()
