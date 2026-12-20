//! The schema-ahead warning is answered from the index, and still fires
//! (TASK-af4c904627be).
//!
//! Every verb used to read the head of every hot entity file at startup to
//! learn whether one declared a schema this build does not read: one read and
//! about 900 bytes per hot file, measured as 81% of `show <id>`'s read system
//! calls at 4,573 hot files (TASK-2e2a2d0f1f97). The refresh already reads every
//! file whose bytes changed, so it records the schema each one declares, and
//! the warning is a question asked of the index after it.
//!
//! Through the binary, because every clause is about what a verb prints: the
//! warning when the file was there at the last refresh and when it was written
//! after it, with a cold index and a warm one, through an index of the previous
//! schema, and without the file being readable at all once the index holds it.

use crate::index_file;
use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@schema-ahead-index";
const AHEAD_ID: &str = "TASK-aaaaaaaaaaaa";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("schema-ahead-index-gitconfig");
        fs::write(
            &p,
            "[commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n[user]\n\tname = t\n\temail = t@example.com\n\
             [gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[core]\n\tautocrlf = false\n",
        )
        .unwrap();
        p
    })
    .as_path()
}

fn spawn(program: &str, dir: &Path, args: &[&str]) -> Output {
    let config = isolated_git_config();
    let root = scratch::root();
    Command::new(program)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_SYSTEM", config)
        .env("ANK_AGENT", AGENT)
        .env("TMPDIR", root)
        .env("TMP", root)
        .env("TEMP", root)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"))
}

fn run(program: &str, dir: &Path, args: &[&str]) -> String {
    let out = spawn(program, dir, args);
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// A repository with `ank init` run in it and one readable task committed.
fn corpus(what: &str) -> (PathBuf, String) {
    let dir = scratch::dir(what);
    run("git", &dir, &["init", "-q", "-b", "main"]);
    run(
        "git",
        &dir,
        &["commit", "-q", "--allow-empty", "-m", "init"],
    );
    run(ANK, &dir, &["init"]);
    run(ANK, &dir, &["config", "default_branch", "main"]);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), "").unwrap();
    let out = run(
        ANK,
        &dir,
        &[
            "new",
            "task",
            "--title",
            "readable",
            "--scope",
            "src/**",
            "--criteria",
            "a criterion",
            "--no-verify",
        ],
    );
    let id = out
        .split_whitespace()
        .find(|w| w.starts_with("TASK-"))
        .unwrap_or_else(|| panic!("new task names no id: {out}"))
        .to_string();
    run("git", &dir, &["add", "-A"]);
    run("git", &dir, &["commit", "-q", "-m", "seed"]);
    (dir, id)
}

/// A hot task declaring the schema after the one this build reads.
fn write_ahead(dir: &Path) -> PathBuf {
    let path = dir.join(".ank/entities").join(format!("{AHEAD_ID}.md"));
    fs::write(
        &path,
        format!(
            "---\nid: {AHEAD_ID}\ntype: task\nslug: newer\ntitle: Written by a newer ank\n\
             created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - src/**\n\
             blocked_by: []\nschema: {}\nversion: 1\n---\n\nFree body.\n",
            ank_core::SCHEMA_VERSION + 1
        ),
    )
    .unwrap();
    path
}

/// The verbs the criterion names, each with what it reads.
fn verbs(id: &str) -> Vec<Vec<String>> {
    [
        vec!["status"],
        vec!["context"],
        vec!["find", "readable"],
        vec!["show", id],
        vec!["log", id],
        vec!["scope", "src"],
        vec!["graph"],
    ]
    .into_iter()
    .map(|v| v.into_iter().map(str::to_string).collect())
    .collect()
}

/// The warning's first line, naming the schema found and the one read.
fn warning(dir: &Path, args: &[String]) -> Option<String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = spawn(ANK, dir, &args);
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    err.lines()
        .find(|l| l.contains("warning:") && l.contains("schema"))
        .map(str::to_string)
}

fn expected_warning_names_one_entity_at_the_next_schema(line: &str) {
    let ahead = ank_core::SCHEMA_VERSION + 1;
    let reads = ank_core::SCHEMA_VERSION;
    assert!(
        line.contains(&format!("schema {ahead}"))
            && line.contains(&format!("reads {reads}"))
            && line.contains("1 entity"),
        "the warning does not name one entity at schema {ahead} against {reads}: {line}"
    );
}

fn every_verb_warns(dir: &Path, id: &str, when: &str) {
    for args in verbs(id) {
        let line = warning(dir, &args)
            .unwrap_or_else(|| panic!("{when}: {args:?} printed no schema-ahead warning"));
        expected_warning_names_one_entity_at_the_next_schema(&line);
    }
}

#[test]
fn a_file_written_after_the_last_refresh_is_warned_about_by_every_verb() {
    let (dir, id) = corpus("schema-ahead-after-refresh");
    // Warm, and nothing ahead yet: no verb says anything.
    for args in verbs(&id) {
        assert_eq!(
            warning(&dir, &args),
            None,
            "{args:?} warned about a corpus this build reads"
        );
    }
    // Written after that refresh: the next verb's refresh is what sees it.
    write_ahead(&dir);
    every_verb_warns(&dir, &id, "written after the last refresh");
    // And once the index holds it, warm, every verb still says so.
    every_verb_warns(&dir, &id, "held by a warm index");
}

#[test]
fn a_cold_index_warns_on_its_first_verb() {
    let (dir, id) = corpus("schema-ahead-cold");
    write_ahead(&dir);
    for args in verbs(&id) {
        index_file::remove_all(&dir.join(".ank"));
        let line = warning(&dir, &args)
            .unwrap_or_else(|| panic!("cold: {args:?} printed no schema-ahead warning"));
        expected_warning_names_one_entity_at_the_next_schema(&line);
    }
}

#[test]
fn a_file_that_goes_back_to_a_schema_this_build_reads_stops_the_warning() {
    let (dir, id) = corpus("schema-ahead-gone");
    let path = write_ahead(&dir);
    every_verb_warns(&dir, &id, "ahead");
    fs::remove_file(&path).unwrap();
    for args in verbs(&id) {
        assert_eq!(
            warning(&dir, &args),
            None,
            "{args:?} still warns about a file that is gone"
        );
    }
}

#[test]
fn quiet_silences_it_and_json_stays_what_it_was() {
    let (dir, id) = corpus("schema-ahead-quiet");
    write_ahead(&dir);
    for args in verbs(&id) {
        let mut quiet: Vec<&str> = args.iter().map(String::as_str).collect();
        quiet.push("--quiet");
        let out = spawn(ANK, &dir, &quiet);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !err.contains("schema"),
            "{quiet:?} still spoke of the schema: {err}"
        );
    }
    // The document a parser reads is the same with the warning and without
    // it: the warning is on stderr, as a line of its own.
    for args in [&["status", "--json"][..], &["find", "--json"][..]] {
        let loud = spawn(ANK, &dir, args);
        let mut quiet = args.to_vec();
        quiet.push("--quiet");
        let silent = spawn(ANK, &dir, &quiet);
        assert!(
            String::from_utf8_lossy(&loud.stderr).contains("corpus at schema"),
            "{args:?} printed no warning: {}",
            String::from_utf8_lossy(&loud.stderr)
        );
        assert_eq!(
            loud.stdout, silent.stdout,
            "{args:?}'s document moved with the warning"
        );
        assert!(
            String::from_utf8_lossy(&loud.stdout)
                .trim_start()
                .starts_with('{'),
            "{args:?} left stdout unparseable"
        );
    }
}

/// **The index answers, and the file is not read**: once the index holds the
/// file under a stat that vouches for it (ADR-1556aaffe0c5), a verb warns about
/// it with the file unreadable. Reading the head of every hot file was the
/// whole of the slope TASK-2e2a2d0f1f97 measured, and this is what a caller can
/// observe of its absence without counting system calls.
#[cfg(unix)]
#[test]
fn a_warm_index_warns_without_reading_the_file() {
    use std::os::unix::fs::PermissionsExt;

    let (dir, id) = corpus("schema-ahead-unread");
    let path = write_ahead(&dir);
    // In the past, so the stat vouches for it rather than falling in the
    // racy window after the index's last write.
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200))
        .unwrap();
    every_verb_warns(&dir, &id, "readable");

    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads through a mode of 000, so the premise does not hold there.
    if fs::read(&path).is_ok() {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        eprintln!("skipped: this user reads a file of mode 000");
        return;
    }
    for args in [vec!["status"], vec!["find", "readable"], vec!["graph"]] {
        let args: Vec<String> = args.into_iter().map(str::to_string).collect();
        let line = warning(&dir, &args);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).ok();
        let line = line
            .unwrap_or_else(|| panic!("{args:?} printed no warning about a file the index holds"));
        expected_warning_names_one_entity_at_the_next_schema(&line);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
}

/// An index left by the previous binary, under this binary's own file name and
/// in the previous schema's shape, is rebuilt, and the rebuilt index warns.
#[test]
fn an_index_of_the_previous_schema_is_rebuilt_and_warns() {
    let (dir, id) = corpus("schema-ahead-previous");
    let ank = dir.join(".ank");
    // Built before the file existed, so the stale index knows nothing of it.
    run(ANK, &dir, &["find", "readable"]);
    write_ahead(&dir);
    let previous = index_file::schema() - 1;
    {
        let conn = rusqlite::Connection::open(index_file::path(&ank)).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE files_previous AS SELECT path, hash, mtime, size, inode FROM files; \
             DROP TABLE files; \
             ALTER TABLE files_previous RENAME TO files; \
             UPDATE meta SET value = '{previous}' WHERE key = 'schema_version';"
        ))
        .unwrap();
    }
    every_verb_warns(&dir, &id, "over an index of the previous schema");

    // And the previous schema's own file, beside this one, is left as it is.
    let theirs = ank.join(format!("index.db.{previous}"));
    fs::copy(index_file::path(&ank), &theirs).unwrap();
    let before = fs::read(&theirs).unwrap();
    for entry in fs::read_dir(&ank).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("index.db") && entry.path() != theirs {
            fs::remove_file(entry.path()).unwrap();
        }
    }
    every_verb_warns(&dir, &id, "beside an index of the previous schema");
    assert!(
        fs::read(&theirs).unwrap() == before,
        "the previous schema's index was rewritten"
    );
}
