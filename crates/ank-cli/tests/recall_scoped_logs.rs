//! `ank recall --task <id>` lists the log entries of other tasks whose scope
//! meets the task's, archived ones included, as information
//! (TASK-ace613a2e9e9, ADR-62243a3a8ab5).
//!
//! **Through the binary**, every clause: a finished task's finding reaches a
//! task in its scope that shares no word with it, a closed task's entry carries
//! its status, a disjoint scope and the machinery stay out, the narrowest
//! meeting ranks first, five cards then one titled line per further entry, the
//! opening and count lines survive a budget that cuts the tail, the section is
//! absent without --task, and nothing is written.

use crate::scratch;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@recall-scoped-logs";

/// The heading every section opens with, and the words it must say.
const HEADING: &str = "LOGS IN THIS SCOPE";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("recall-scoped-logs-gitconfig");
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

fn spawn(program: &str) -> Command {
    let mut c = Command::new(program);
    let config = isolated_git_config();
    c.env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_SYSTEM", config)
        .env("NO_COLOR", "1")
        .env_remove("ANK_GUARD_EDIT")
        .env_remove("ANK_GUARD_CORPUS")
        .env_remove("ANK_PERMISSIONS_ENFORCE")
        .env_remove("ANK_INDEX_STEPS");
    let root = scratch::root();
    c.env("TMPDIR", root).env("TMP", root).env("TEMP", root);
    c
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = spawn("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be on PATH");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn ank(dir: &Path, args: &[&str]) -> Output {
    spawn(ANK)
        .args(args)
        .current_dir(dir)
        .env("ANK_AGENT", AGENT)
        .output()
        .expect("the binary runs")
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = ank(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "ank {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// A JSON document, read by the YAML parser the suite already links.
fn parse(json: &str) -> serde_yaml::Value {
    serde_yaml::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"))
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn refs(dir: &Path) -> String {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/ank/",
        ],
    )
}

/// An empty repository with ank initialised and the paths the scopes name.
fn empty(name: &str) -> PathBuf {
    let dir = scratch::dir(name);
    git(&dir, &["init", "-q", "-b", "main"]);
    ok(&dir, &["init"]);
    ok(&dir, &["config", "default_branch", "main"]);
    for d in ["x", "t", "z"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    fs::write(dir.join("x/y.rs"), "\n").unwrap();
    fs::write(dir.join("t/a.rs"), "\n").unwrap();
    fs::write(dir.join("z/w.rs"), "\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "seed"]);
    dir
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", message, "--allow-empty"]);
}

/// The id `ank new task` printed.
fn new_task(dir: &Path, title: &str, scope: &[&str], criteria: &str) -> String {
    let mut args = vec![
        "new",
        "task",
        "--title",
        title,
        "--criteria",
        criteria,
        "--no-verify",
    ];
    for s in scope {
        args.push("--scope");
        args.push(s);
    }
    let out = ok(dir, &args);
    out.split_whitespace()
        .find(|w| w.starts_with("TASK-"))
        .unwrap_or_else(|| panic!("new task names no id: {out}"))
        .to_string()
}

fn write_entity(dir: &Path, archived: bool, id: &str, text: String) {
    let root = if archived {
        dir.join(".ank/archive/entities")
    } else {
        dir.join(".ank/entities")
    };
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join(format!("{id}.md")), text).unwrap();
}

fn task_file(dir: &Path, id: &str, title: &str, status: &str, scope: &[&str]) {
    let scope: String = scope.iter().map(|s| format!("  - {s}\n")).collect();
    write_entity(
        dir,
        false,
        id,
        format!(
            "---\nid: {id}\ntype: task\nslug: example\ntitle: {title}\n\
             created: 2026-07-01T00:00:00Z\nstatus: {status}\nscope:\n{scope}\
             blocked_by: []\ndone_criteria: |\n  {title}, and measured.\n\
             criteria_by: creator\nschema: 4\nversion: 1\n---\n\nBody.\n"
        ),
    );
}

#[allow(clippy::too_many_arguments)]
fn log_file(
    dir: &Path,
    archived: bool,
    id: &str,
    about: &str,
    title: &str,
    created: &str,
    scope: &[&str],
) {
    let scope: String = scope.iter().map(|s| format!("  - {s}\n")).collect();
    write_entity(
        dir,
        archived,
        id,
        format!(
            "---\nid: {id}\ntype: log\ntitle: \"{title}\"\ncreated: {created}\n\
             author: someone@example\nscope:\n{scope}about: {about}\nseq: 1\n\
             schema: 4\nversion: 1\n---\n"
        ),
    );
}

/// The lines of the section, from its heading to the line that counts it.
fn section(page: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with(HEADING) {
            inside = true;
        }
        if inside {
            out.push(line.to_string());
            if line.trim_start().contains(" in this scope, ") {
                break;
            }
        }
    }
    out
}

/// The ranked part of the page: everything before RELATED and the section.
fn ranked(page: &str) -> String {
    page.lines()
        .take_while(|l| !l.starts_with("RELATED") && !l.starts_with(HEADING))
        .collect::<Vec<_>>()
        .join("\n")
}

fn scoped_ids(json: &serde_yaml::Value) -> Vec<String> {
    json["scoped_logs"]
        .as_sequence()
        .unwrap_or_else(|| panic!("no scoped_logs: {json:?}"))
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// What the section lists
// ---------------------------------------------------------------------------

/// Task A, scoped `x/**`, logs a finding and is done, so its entries are
/// archived. Task B, claimed on `x/y.rs` and sharing no word with that log,
/// sees it with A's status; a closed task's entry in the scope shows `closed`;
/// a disjoint scope, B's own entries and A's creation and done records do not
/// appear; the log never enters the ranked rows; and nothing is written.
#[test]
fn a_finished_tasks_finding_reaches_a_task_in_its_scope_that_shares_no_word_with_it() {
    let dir = empty("recall-scoped-finding");

    let a = new_task(
        &dir,
        "Alpha widget storage",
        &["x/**"],
        "alpha widgets are stored",
    );
    commit(&dir, "a");
    ok(&dir, &["claim", &a]);
    ok(
        &dir,
        &[
            "log",
            "dead end: the frobnicator rejects quux on cold start",
        ],
    );
    let head = git(&dir, &["rev-parse", "HEAD"]);
    ok(&dir, &["done", "--proof", &format!("commit:{head}")]);
    commit(&dir, "a done");
    assert!(
        fs::read_dir(dir.join(".ank/archive/entities"))
            .map(|d| d.count() >= 2)
            .unwrap_or(false),
        "done archived A's entries"
    );

    // A closed task in the same scope, and a task in a disjoint one.
    task_file(
        &dir,
        "TASK-0000000000d1",
        "Delta was abandoned",
        "closed",
        &["x/**"],
    );
    log_file(
        &dir,
        false,
        "LOG-0000000000d2",
        "TASK-0000000000d1",
        "workaround: pin the zorblax to version three",
        "2026-08-01T00:00:00Z",
        &["x/**"],
    );
    task_file(
        &dir,
        "TASK-0000000000c1",
        "Charlie elsewhere",
        "open",
        &["z/**"],
    );
    log_file(
        &dir,
        false,
        "LOG-0000000000c2",
        "TASK-0000000000c1",
        "cause: the zeppelin cache is stale",
        "2026-08-02T00:00:00Z",
        &["z/**"],
    );

    let b = new_task(
        &dir,
        "Bravo parser handles commas",
        &["x/y.rs"],
        "bravo handles commas",
    );
    commit(&dir, "b");
    ok(&dir, &["claim", &b]);
    ok(&dir, &["log", "bravo own note about semicolons"]);
    commit(&dir, "b log");

    let refs_before = refs(&dir);
    let entities_before = snapshot(&dir.join(".ank/entities"));
    let archive_before = snapshot(&dir.join(".ank/archive"));

    let page = ok(&dir, &["recall", "--task", &b]);
    let lines = section(&page);
    let text = lines.join("\n");
    assert!(!lines.is_empty(), "the section is on the page: {page}");
    assert!(
        text.contains("dead end: the frobnicator rejects quux on cold start"),
        "A's finding: {text}"
    );
    assert!(
        text.contains(&format!("about {a} done")),
        "with A's status: {text}"
    );
    assert!(
        text.contains("workaround: pin the zorblax")
            && text.contains("about TASK-0000000000d1 closed"),
        "a closed task's entry, with its status: {text}"
    );
    assert!(!text.contains("zeppelin"), "a disjoint scope: {text}");
    assert!(!text.contains("semicolons"), "B's own entries: {text}");
    assert!(
        !text.contains("created (version"),
        "the creation record: {text}"
    );
    assert!(!text.contains("done, proof"), "the done record: {text}");

    let json = parse(&ok(&dir, &["recall", "--task", &b, "--json"]));
    let ids = scoped_ids(&json);
    assert_eq!(
        ids.len(),
        2,
        "the finding and the closed task's entry: {ids:?}"
    );
    for row in json["scoped_logs"].as_sequence().unwrap() {
        assert_eq!(row["binding"].as_bool(), Some(false), "{row:?}");
    }
    let ranked_rows: Vec<String> = json["results"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect();
    for id in &ids {
        assert!(!ranked_rows.contains(id), "{id} entered the ranked rows");
        assert!(
            !ranked(&page).contains(id.as_str()),
            "{id} on a ranked card"
        );
    }

    assert_eq!(
        refs_before,
        refs(&dir),
        "every ref, the claim's frozen hashes included"
    );
    assert_eq!(entities_before, snapshot(&dir.join(".ank/entities")));
    assert_eq!(archive_before, snapshot(&dir.join(".ank/archive")));
    let _ = fs::remove_dir_all(&dir);
}

/// B on `x/y.rs` and `t/**`; five tasks under `t/**` each logged recently, one
/// task on `x/**` logged long before, archived. The narrow meeting comes first,
/// then the most recent; five are cards and the sixth a titled line; the order
/// is the same on two runs; --json carries all six, the first five marked card.
fn ranking_corpus(name: &str) -> PathBuf {
    let dir = empty(name);
    task_file(
        &dir,
        "TASK-0000000000b0",
        "Bravo reads both",
        "open",
        &["x/y.rs", "t/**"],
    );
    task_file(
        &dir,
        "TASK-0000000000a0",
        "Narrow neighbour",
        "done",
        &["x/**"],
    );
    log_file(
        &dir,
        true,
        "LOG-0000000000a9",
        "TASK-0000000000a0",
        "shortcut: generate only the yak schema",
        "2026-07-02T00:00:00Z",
        &["x/**"],
    );
    for n in 1..=5 {
        let t = format!("TASK-00000000001{n}");
        task_file(&dir, &t, &format!("Broad neighbour {n}"), "open", &["t/**"]);
        log_file(
            &dir,
            false,
            &format!("LOG-00000000002{n}"),
            &t,
            &format!("note {n} from the broad side"),
            &format!("2026-08-0{n}T00:00:00Z"),
            &["t/**"],
        );
    }
    commit(&dir, "ranking");
    dir
}

#[test]
fn the_narrowest_meeting_comes_first_then_the_most_recent() {
    let dir = ranking_corpus("recall-scoped-ranking");
    let json = parse(&ok(
        &dir,
        &["recall", "--task", "TASK-0000000000b0", "--json"],
    ));
    assert_eq!(
        scoped_ids(&json),
        vec![
            "LOG-0000000000a9",
            "LOG-000000000025",
            "LOG-000000000024",
            "LOG-000000000023",
            "LOG-000000000022",
            "LOG-000000000021",
        ],
        "the older narrow entry first, then the broad ones newest first"
    );
    let cards: Vec<bool> = json["scoped_logs"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|r| r["card"].as_bool().unwrap())
        .collect();
    assert_eq!(cards, vec![true, true, true, true, true, false]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn five_cards_then_the_sixth_by_its_title_in_the_same_order_twice() {
    let dir = ranking_corpus("recall-scoped-tail");
    let first = ok(&dir, &["recall", "--task", "TASK-0000000000b0"]);
    let second = ok(&dir, &["recall", "--task", "TASK-0000000000b0"]);
    assert_eq!(section(&first), section(&second), "two runs, one order");
    let lines = section(&first);
    let opening = &lines[0];
    assert!(
        opening.contains("ordered by scope and not by value") && opening.contains("every title"),
        "the opening line: {opening}"
    );
    // A card is its head line and an excerpt line under it; a tail entry is
    // one line and nothing under it.
    let heads: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("LOG-"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(heads.len(), 6, "six entries: {lines:?}");
    for &i in &heads[..5] {
        assert!(
            lines[i + 1].trim_start().starts_with('>'),
            "a card carries an excerpt: {lines:?}"
        );
    }
    let sixth = &lines[heads[5]];
    assert!(
        sixth.contains("LOG-000000000021") && sixth.contains("note 1 from the broad side"),
        "the sixth by its title: {sixth}"
    );
    assert!(
        !lines[heads[5] + 1].trim_start().starts_with('>'),
        "the sixth is one line: {lines:?}"
    );
    let count = lines.last().unwrap();
    assert!(
        count.contains("6 in this scope, 6 shown"),
        "the count: {count}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_small_budget_cuts_the_tail_and_keeps_the_opening_and_the_count() {
    let dir = ranking_corpus("recall-scoped-budget");
    ok(&dir, &["config", "context_budget", "300"]);
    let page = ok(&dir, &["recall", "--task", "TASK-0000000000b0"]);
    let lines = section(&page);
    assert!(
        lines
            .first()
            .is_some_and(|l| l.contains("ordered by scope and not by value")),
        "the opening line survives: {page}"
    );
    // Within the section: RELATED may name the same entry by its own rule.
    assert!(
        !lines.join("\n").contains("note 1 from the broad side"),
        "the tail is cut: {page}"
    );
    let count = lines.last().unwrap();
    assert!(
        count.contains("6 in this scope, ") && !count.contains("6 shown"),
        "the count gives the total: {count}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn without_task_there_is_no_section() {
    let dir = ranking_corpus("recall-scoped-absent");
    let page = ok(&dir, &["recall", "note from the broad side"]);
    assert!(!page.contains(HEADING), "{page}");
    let json = parse(&ok(&dir, &["recall", "note from the broad side", "--json"]));
    assert!(json.get("scoped_logs").is_none(), "{json:?}");
    let _ = fs::remove_dir_all(&dir);
}
