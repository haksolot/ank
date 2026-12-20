//! A verb not asked for the archive answers the same whatever the index holds
//! for the archive (TASK-f2bc939dad7d).
//!
//! The reads of `files` an index not asked for the archive makes select the
//! hot rows in the query now, where they read every row and dropped the
//! archive's after. What a verb prints must not move with that: through the
//! binary, on a corpus whose archive holds a task and whose hot half holds
//! another of the same title, every verb answers byte for byte the same on an
//! index that has never held an archived row and on one an asking open filled,
//! with `--all` and without.

use crate::index_file;
use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@hot-rows";
const TITLE: &str = "Twin title";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("hot-rows-gitconfig");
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
        .env("NO_COLOR", "1")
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

fn new_task(dir: &Path, criteria: &str) -> String {
    let out = run(
        ANK,
        dir,
        &[
            "new",
            "task",
            "--title",
            TITLE,
            "--scope",
            "src/**",
            "--criteria",
            criteria,
            "--no-verify",
        ],
    );
    out.split_whitespace()
        .find(|w| w.starts_with("TASK-"))
        .unwrap_or_else(|| panic!("new task names no id: {out}"))
        .to_string()
}

/// A corpus whose archive holds one task titled [`TITLE`] and whose hot half
/// holds another of the same title: `(dir, archived, hot)`.
fn twins() -> (PathBuf, String, String) {
    let dir = scratch::dir("hot-rows");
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
    let archived = new_task(&dir, "the twin that went cold");
    let hot = new_task(&dir, "the twin still hot");
    fs::create_dir_all(dir.join(".ank/archive/entities")).unwrap();
    fs::rename(
        dir.join(".ank/entities").join(format!("{archived}.md")),
        dir.join(".ank/archive/entities")
            .join(format!("{archived}.md")),
    )
    .unwrap();
    run("git", &dir, &["add", "-A"]);
    run("git", &dir, &["commit", "-q", "-m", "seed"]);
    (dir, archived, hot)
}

/// The verbs a reader runs, with `--all` where the verb takes it.
fn verbs(archived: &str, hot: &str) -> Vec<Vec<String>> {
    [
        vec!["status"],
        vec!["context"],
        vec!["context", "src"],
        vec!["find", "Twin"],
        vec!["find", "Twin", "--all"],
        vec!["find", "--json"],
        vec!["find", "--json", "--all"],
        vec!["show", hot],
        vec!["show", archived],
        vec!["log", hot],
        vec!["log", archived],
        vec!["scope", "src"],
        vec!["graph"],
        vec!["graph", "--all"],
        vec!["review"],
    ]
    .into_iter()
    .map(|v| v.into_iter().map(str::to_string).collect())
    .collect()
}

/// Exit code, stdout and stderr, as one comparable text.
fn answer(dir: &Path, args: &[String]) -> String {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = spawn(ANK, dir, &args);
    format!(
        "exit {:?}\n--- stdout\n{}--- stderr\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn every_verb_answers_the_same_whether_the_index_holds_the_archives_rows_or_not() {
    let (dir, archived, hot) = twins();
    let ank = dir.join(".ank");

    // Each verb on an index built for it alone: one not asked for the archive
    // has never held an archived row.
    let mut cold = Vec::new();
    for args in verbs(&archived, &hot) {
        index_file::remove_all(&ank);
        cold.push(answer(&dir, &args));
    }

    // The same verbs on one index an asking open filled with the archive's
    // rows first, so every read not asked for them has them to leave out.
    index_file::remove_all(&ank);
    spawn(ANK, &dir, &["check"]);
    for (args, before) in verbs(&archived, &hot).iter().zip(&cold) {
        let after = answer(&dir, args);
        assert_eq!(
            &after, before,
            "{args:?} answered differently on an index holding the archive's rows"
        );
    }
}

#[test]
fn the_twin_in_the_archive_is_listed_only_when_asked_for() {
    let (dir, archived, hot) = twins();
    // The archive's rows in the index before the reads that leave them out.
    spawn(ANK, &dir, &["check"]);

    // A listing names an id by its shortest unambiguous prefix, nine
    // characters at least.
    let (hot_short, archived_short) = (&hot[..9], &archived[..9]);
    let plain = run(ANK, &dir, &["find", "Twin"]);
    assert!(
        plain.contains(hot_short),
        "find without --all lost the hot twin:\n{plain}"
    );
    assert!(
        !plain.contains(archived_short),
        "find without --all listed the archived twin:\n{plain}"
    );

    let all = run(ANK, &dir, &["find", "Twin", "--all"]);
    assert!(
        all.contains(hot_short),
        "find --all lost the hot twin:\n{all}"
    );
    let line = all
        .lines()
        .find(|l| l.contains(archived_short))
        .unwrap_or_else(|| panic!("find --all did not list the archived twin:\n{all}"));
    assert!(
        line.contains("archived"),
        "the archived twin is not marked archived: {line}"
    );

    let json = run(ANK, &dir, &["find", "--json"]);
    assert!(json.contains(&hot) && !json.contains(&archived), "{json}");
    let json_all = run(ANK, &dir, &["find", "--json", "--all"]);
    assert!(
        json_all.contains(&hot) && json_all.contains(&archived),
        "{json_all}"
    );

    // And the hot twin's show is its own, never the archived one's.
    let show = run(ANK, &dir, &["show", &hot]);
    assert!(show.contains("the twin still hot"), "{show}");
    assert!(!show.contains("the twin that went cold"), "{show}");
}
