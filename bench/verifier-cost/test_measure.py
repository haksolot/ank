"""Tests of the pure parts of measure.py: run with
`python3 -m unittest discover -s bench/verifier-cost`."""

import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import measure as m  # noqa: E402


class Globs(unittest.TestCase):
    def test_double_star_matches_everything(self):
        self.assertTrue(m.glob_match("**", "a/b/c.rs"))
        self.assertTrue(m.glob_match("**", "README.md"))

    def test_directory_double_star(self):
        self.assertTrue(m.glob_match("crates/x/**", "crates/x/src/lib.rs"))
        self.assertFalse(m.glob_match("crates/x/**", "crates/y/src/lib.rs"))

    def test_middle_double_star_matches_zero_directories(self):
        self.assertTrue(m.glob_match("crates/**/*.rs", "crates/a.rs"))
        self.assertTrue(m.glob_match("crates/**/*.rs", "crates/a/b/c.rs"))
        self.assertFalse(m.glob_match("crates/**/*.rs", "crates/a/b/c.toml"))

    def test_single_star_crosses_separators_like_ank(self):
        # ank compiles its globs without literal_separator.
        self.assertTrue(m.glob_match("crates/*/Cargo.toml", "crates/a/Cargo.toml"))
        self.assertTrue(m.glob_match("crates/*/Cargo.toml", "crates/a/b/Cargo.toml"))

    def test_literal_names(self):
        self.assertTrue(m.glob_match("Cargo.toml", "Cargo.toml"))
        self.assertFalse(m.glob_match("Cargo.toml", "Cargo.tomlx"))
        self.assertFalse(m.glob_match("Cargo.toml", "x/Cargo.toml"))

    def test_braces_with_empty_alternative(self):
        self.assertTrue(m.glob_match("go.mod{,.jinja}", "go.mod"))
        self.assertTrue(m.glob_match("go.mod{,.jinja}", "go.mod.jinja"))


class WholeTree(unittest.TestCase):
    def test_no_inputs_or_double_star_reads_the_whole_tree(self):
        self.assertTrue(m.whole_tree(None))
        self.assertTrue(m.whole_tree(["**", "x.toml"]))
        self.assertFalse(m.whole_tree(["src/**"]))


class PickEdit(unittest.TestCase):
    VERIFIERS = {
        "all": m.Verifier("all", ["**"], True),
        "none": m.Verifier("none", None, False),
        "fmt": m.Verifier("fmt", ["**/*.rs", "rustfmt.toml"], True),
        "core": m.Verifier("core", ["core/**"], True),
        "lib": m.Verifier("lib", ["core/**", "lib/**"], True),
        "bench": m.Verifier("bench", ["bench/**"], False),
    }

    def test_picks_a_file_one_scoped_verifier_matches_preferring_a_default(self):
        files = ["core/a.rs", "bench/run.py", "rustfmt.toml", "lib/x.toml"]
        path, name = m.pick_edit(files, self.VERIFIERS)
        # core/a.rs: fmt, core, lib; bench/run.py: bench (not default);
        # rustfmt.toml: fmt (default); lib/x.toml: lib (default).
        self.assertIn((path, name), [("rustfmt.toml", "fmt"), ("lib/x.toml", "lib")])
        self.assertEqual((path, name), ("lib/x.toml", "lib"))

    def test_falls_back_to_a_non_default_verifier(self):
        path, name = m.pick_edit(["core/a.rs", "bench/run.py"], self.VERIFIERS)
        self.assertEqual((path, name), ("bench/run.py", "bench"))

    def test_skips_files_it_cannot_edit_safely(self):
        self.assertIsNone(m.pick_edit(["bench/blob.bin"], self.VERIFIERS))

    def test_edit_line_follows_the_file_type(self):
        self.assertEqual(m.edit_line("a/b.rs"), "// verifier-cost edit\n")
        self.assertEqual(m.edit_line("a/b.py"), "# verifier-cost edit\n")
        self.assertEqual(m.edit_line("a/b.md"), "verifier-cost edit\n")
        self.assertIsNone(m.edit_line("Cargo.lock"))
        self.assertIsNone(m.edit_line("a/b.json"))


class Registry(unittest.TestCase):
    def write(self, d, name, verifier, inputs, ok=True, exit=0, at=1000):
        with open(os.path.join(d, name), "w") as f:
            f.write(
                f"verifier: {verifier}\ninputs: {inputs}\nok: {'true' if ok else 'false'}\n"
                f"exit: {exit}\nby: me\nat: {at}\nref: local/x@y\n"
            )

    def test_reads_every_entry_and_skips_temporaries(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            self.write(d, "aa", "core@111", "k1")
            with open(os.path.join(d, ".aa.123"), "w") as f:
                f.write("half")
            reg = m.read_registry(d)
        self.assertEqual(list(reg), ["aa"])
        self.assertEqual(reg["aa"].name, "core")
        self.assertEqual(reg["aa"].at, 1000)
        self.assertTrue(reg["aa"].passed)

    def test_absent_registry_is_empty(self):
        self.assertEqual(m.read_registry("/nonexistent/ank/runs"), {})

    def test_forge_moves_every_entry_back(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            self.write(d, "aa", "core@111", "k1", at=5000)
            self.write(d, "bb", "fmt@222", "k2", at=6000)
            n = m.forge_registry(d, 100)
            reg = m.read_registry(d)
        self.assertEqual(n, 2)
        self.assertEqual({e.at for e in reg.values()}, {100})
        self.assertEqual(reg["aa"].inputs, "k1")


def entry(verifier, inputs, ok=True, exit=0, at=1000):
    return m.Entry(verifier, inputs, ok, exit, at)


class Reasons(unittest.TestCase):
    NOW = 2000
    MAX = 500

    def derive(self, before, after, inputs=["src/**"], mode="done"):
        return m.derive_reason("core", inputs, before, after, mode, self.NOW, self.MAX)

    def test_no_entry_for_the_verifier(self):
        after = {"f1": entry("core@d1", "k1")}
        self.assertEqual(self.derive({}, after), "no-entry")

    def test_inputs_changed(self):
        before = {"f0": entry("core@d1", "k0")}
        after = dict(before, f1=entry("core@d1", "k1"))
        self.assertEqual(self.derive(before, after), "key-changed-inputs")

    def test_whole_tree_changed_for_a_verifier_reading_everything(self):
        before = {"f0": entry("core@d1", "k0")}
        after = dict(before, f1=entry("core@d1", "k1"))
        self.assertEqual(self.derive(before, after, inputs=None), "key-changed-whole-tree")
        self.assertEqual(self.derive(before, after, inputs=["**"]), "key-changed-whole-tree")

    def test_definition_changed(self):
        before = {"f0": entry("core@d0", "k0")}
        after = dict(before, f1=entry("core@d1", "k0"))
        self.assertEqual(self.derive(before, after), "key-changed-definition")

    def test_another_verifier_entry_is_not_this_ones(self):
        before = {"f0": entry("core-extra@d1", "k0")}
        after = dict(before, f1=entry("core@d1", "k1"))
        self.assertEqual(self.derive(before, after), "no-entry")

    def test_expired(self):
        before = {"f1": entry("core@d1", "k1", at=self.NOW - self.MAX - 1)}
        after = {"f1": entry("core@d1", "k1", at=self.NOW + 5)}
        self.assertEqual(self.derive(before, after), "expired")

    def test_last_failed(self):
        before = {"f1": entry("core@d1", "k1", ok=False, exit=1, at=self.NOW - 1)}
        after = {"f1": entry("core@d1", "k1", at=self.NOW + 5)}
        self.assertEqual(self.derive(before, after), "last-failed")

    def test_fresh_and_verify(self):
        before = {"f1": entry("core@d1", "k1", at=self.NOW - 1)}
        after = {"f1": entry("core@d1", "k1", at=self.NOW + 5)}
        self.assertEqual(self.derive(before, after, mode="fresh"), "fresh")
        self.assertEqual(self.derive(before, after, mode="verify"), "verify-never-reuses")
        self.assertEqual(self.derive(before, after, mode="done"), "unexplained")

    def test_a_run_nothing_recorded(self):
        self.assertEqual(self.derive({}, {}), "unrecorded")


class Output(unittest.TestCase):
    def test_parses_ran_failed_reused_and_skipped(self):
        text = (
            "running: core ... ok (12.5s)\n"
            "running: fmt ... FAILED (0.3s)\n"
            "running: lib ... reused (local, by me)\n"
            "3 file(s) changed since abc; ran 2 of 5 verifier(s), recorded for reuse\n"
            "  bench  skipped, no input changed\n"
        )
        got = m.parse_ank_output(text)
        self.assertEqual(got["core"], ("ran", "ok", 12.5))
        self.assertEqual(got["fmt"], ("ran", "FAILED", 0.3))
        self.assertEqual(got["lib"], ("reused", "", None))
        self.assertEqual(got["bench"], ("skipped", "", None))

    def test_strips_colour(self):
        got = m.parse_ank_output("running: core ... \x1b[32mok\x1b[0m (1.0s)\n")
        self.assertEqual(got["core"], ("ran", "ok", 1.0))


class Counts(unittest.TestCase):
    def test_rustc_log_counts_per_verifier(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            p = os.path.join(d, "rustc.log")
            with open(p, "w") as f:
                f.write("core\ncore\nfmt\n\n")
            self.assertEqual(m.count_rustc(p), {"core": 2, "fmt": 1, "": 1})

    def test_git_trace_counts_processes(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            p = os.path.join(d, "trace")
            with open(p, "w") as f:
                f.write(
                    "12:00:00.1 git.c:463 trace: built-in: git rev-parse HEAD\n"
                    "12:00:00.2 run-command.c:659 trace: run_command: git gc\n"
                    "12:00:00.3 git.c:463 trace: built-in: git gc\n"
                )
            self.assertEqual(m.count_git_trace(p), 2)

    def test_trace2_attributes_processes_to_verifiers(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            p = os.path.join(d, "trace2")
            with open(p, "w") as f:
                f.write(
                    '{"event":"start","sid":"a"}\n'
                    '{"event":"start","sid":"a/b"}\n'
                    '{"event":"def_param","sid":"a/b","param":"ANK_VERIFIER","value":"core"}\n'
                    '{"event":"start","sid":"c"}\n'
                    '{"event":"def_param","sid":"c","param":"ANK_VERIFIER","value":"core"}\n'
                    '{"event":"def_param","sid":"c","param":"OTHER","value":"x"}\n'
                )
            self.assertEqual(m.count_trace2(p), {"": 1, "core": 2})

    def test_missing_logs_count_nothing(self):
        self.assertEqual(m.count_rustc("/nonexistent"), {})
        self.assertEqual(m.count_git_trace("/nonexistent"), 0)
        self.assertEqual(m.count_trace2("/nonexistent"), {})


class Wrapper(unittest.TestCase):
    def test_passes_every_variable_through_and_logs_the_verifier(self):
        # Cargo hands rustc CARGO_BIN_EXE_<bin>, and a bin may carry a '-':
        # dash drops such a name on exec, which made the first run of this
        # script fail to compile the integration tests it was measuring.
        import subprocess

        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            wrapper = m.write_wrapper(os.path.join(d, "bin"))
            log = os.path.join(d, "rustc.log")
            env = dict(os.environ, VC_RUSTC_LOG=log, VC_INNER_WRAPPER="", ANK_VERIFIER="core")
            env["CARGO_BIN_EXE_entity-fields"] = "/x/entity-fields"
            out = subprocess.run(
                [wrapper, sys.executable, "-c", "import os; print(os.environ['CARGO_BIN_EXE_entity-fields'])"],
                env=env, stdout=subprocess.PIPE, text=True, check=True,
            ).stdout
            self.assertEqual(out.strip(), "/x/entity-fields")
            self.assertEqual(m.count_rustc(log), {"core": 1})


class Durations(unittest.TestCase):
    def test_units(self):
        self.assertEqual(m.parse_duration("24h"), 86400)
        self.assertEqual(m.parse_duration("30m"), 1800)
        self.assertEqual(m.parse_duration("2d"), 172800)
        self.assertEqual(m.parse_duration("45s"), 45)


class Share(unittest.TestCase):
    def test_a_share_of_nothing_is_no_share(self):
        self.assertEqual(m.share(1.0, 4.0), "25%")
        self.assertEqual(m.share(0.0, 0.0), "-")


class WorkDir(unittest.TestCase):
    def test_refuses_tmp(self):
        self.assertIsNotNone(m.refuse_workdir("/tmp"))
        self.assertIsNotNone(m.refuse_workdir("/tmp/x"))
        self.assertIsNone(m.refuse_workdir("/home/u/work"))


class Compare(unittest.TestCase):
    def test_counts_runs_that_became_reused_and_the_seconds_removed(self):
        base = [
            m.Row("3", "core", "ran", "key-changed-whole-tree", 40.0, 10, 5),
            m.Row("8", "core", "ran", "expired", 30.0, 0, 5),
            m.Row("8", "fmt", "ran", "expired", 1.0, 0, 0),
            m.Row("4", "core", "ran", "no-entry", 99.0, 0, 0),
        ]
        other = [
            m.Row("3", "core", "skipped", "", None, 0, 0),
            m.Row("8", "core", "reused", "", None, 0, 0),
            m.Row("8", "fmt", "ran", "expired", 1.0, 0, 0),
        ]
        got = m.compare(base, other, steps={"3", "8"})
        self.assertEqual(got["became_not_run"], [("3", "core", "skipped", 40.0), ("8", "core", "reused", 30.0)])
        self.assertEqual(got["seconds_removed"], 70.0)

    def test_only_the_named_verifiers(self):
        base = [m.Row("8", "core", "ran", "x", 30.0, 0, 0), m.Row("8", "fmt", "ran", "x", 1.0, 0, 0)]
        other = [m.Row("8", "core", "reused", "", None, 0, 0), m.Row("8", "fmt", "reused", "", None, 0, 0)]
        got = m.compare(base, other, steps={"8"}, only={"core"})
        self.assertEqual(got["became_not_run"], [("8", "core", "reused", 30.0)])


if __name__ == "__main__":
    unittest.main()
