"""Tests of probe.py's pure parts. Run from the repository root:

    python3 -m unittest discover -s bench/stat-walk -t bench/stat-walk

The directory's name is not an importable package, so the bench job's
discovery (`-s bench`) never reaches these, and nothing in CI runs probe.py.
"""

import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import probe  # noqa: E402


class DirChanges(unittest.TestCase):
    def test_names_each_field_that_moved(self):
        before = {"mtime": 10, "size": 4096, "inode": 7}
        after = {"mtime": 11, "size": 4096, "inode": 7}
        self.assertEqual(probe.dir_changes(before, after), {"mtime": True, "size": False, "inode": False})

    def test_a_field_unknown_on_either_side_is_unknown(self):
        before = {"mtime": 10, "size": None, "inode": 7}
        after = {"mtime": 10, "size": 0, "inode": 7}
        self.assertEqual(probe.dir_changes(before, after)["size"], None)


class ParseInotify(unittest.TestCase):
    def test_reads_every_event_with_its_padded_name(self):
        def ev(mask, name):
            raw = name.encode() + b"\0"
            raw += b"\0" * (-len(raw) % 16)
            return struct.pack("iIII", 1, mask, 0, len(raw)) + raw

        buf = ev(0x2, "TASK-1.md") + ev(0x100, "x") + struct.pack("iIII", 1, 0x4, 0, 0)
        self.assertEqual(
            probe.parse_inotify(buf),
            [(0x2, "TASK-1.md"), (0x100, "x"), (0x4, "")],
        )


class Verdict(unittest.TestCase):
    def row(self, **kw):
        r = {
            "changed": True,
            "dir": {"mtime": False, "size": False, "inode": False},
            "ank_sees": True,
            "notify": 0,
        }
        r.update(kw)
        return r

    def test_directory_misses_a_content_change_that_leaves_it_still(self):
        self.assertEqual(probe.misses(self.row())["dir"], True)

    def test_directory_vouches_only_when_a_field_moved(self):
        r = self.row(dir={"mtime": True, "size": False, "inode": False})
        self.assertEqual(probe.misses(r)["dir"], False)

    def test_an_unknown_field_is_not_a_move(self):
        r = self.row(dir={"mtime": False, "size": None, "inode": False})
        self.assertEqual(probe.misses(r)["dir"], True)

    def test_nothing_to_miss_when_the_content_did_not_change(self):
        got = probe.misses(self.row(changed=False, ank_sees=False))
        self.assertEqual(got, {"dir": False, "notify": False, "refresh": False})

    def test_refresh_and_notifier_judged_on_their_own_columns(self):
        got = probe.misses(self.row(ank_sees=False, notify=3))
        self.assertEqual(got["refresh"], True)
        self.assertEqual(got["notify"], False)

    def test_a_notifier_not_measured_is_unknown(self):
        self.assertIsNone(probe.misses(self.row(notify=None))["notify"])


class Table(unittest.TestCase):
    def test_one_line_per_case_aligned(self):
        rows = [
            {
                "case": "in place",
                "changed": True,
                "dir": {"mtime": False, "size": False, "inode": False},
                "file_inode": False,
                "hashed": 1,
                "indexed": 1,
                "ank_sees": True,
                "notify": 2,
            }
        ]
        text = probe.table(rows)
        lines = text.splitlines()
        self.assertEqual(len(lines), 2)
        self.assertIn("in place", lines[1])
        self.assertIn("MISS", lines[1])  # the directory misses it
        self.assertTrue(lines[0].startswith("case"))


if __name__ == "__main__":
    unittest.main()
