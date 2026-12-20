//! The links somebody wrote, held by the index and followed by `ank recall`
//! (TASK-8f92c1fc9a86, ADR-62243a3a8ab5).
//!
//! **Through the binary**, every clause: a superseded document is answered by
//! the accepted head of its succession and named on the card, the entities one
//! written link away from the first cards are listed apart under RELATED and
//! never ranked, the page is the same bytes from a cold index, an index of the
//! previous shape is rebuilt, and a cold rebuild carrying links stays linear by
//! the SQLite step count.

use crate::index_file;
use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@recall-links";

/// Retired twice over: superseded by MIDDLE, itself superseded by HEAD. The
/// only entity carrying the word "huckleberry".
const RETIRED: &str = "ADR-0000000000a0";
/// Superseded by HEAD, and the only entity carrying the word "loganberry".
const MIDDLE: &str = "ADR-0000000000a1";
/// The accepted head of the succession, sharing no term with either query.
const HEAD: &str = "ADR-0000000000a2";
/// A task about quinces, whose body cites PERSIMMON.
const QUINCE: &str = "TASK-0000000000b1";
/// A second quince task, blocked by QUINCE and citing PERSIMMON as well.
const QUINCE_TWO: &str = "TASK-0000000000b2";
/// Cited by both quince tasks, sharing no term with "quince".
const PERSIMMON: &str = "ADR-0000000000c1";
/// Blocked by QUINCE, sharing no term with "quince".
const APRICOT: &str = "TASK-0000000000d1";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("recall-links-gitconfig");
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

fn write(dir: &Path, id: &str, text: String) {
    fs::write(dir.join(".ank/entities").join(format!("{id}.md")), text).unwrap();
}

fn task(dir: &Path, id: &str, title: &str, blocked_by: &str, body: &str) {
    write(
        dir,
        id,
        format!(
            "---\nid: {id}\ntype: task\nslug: example\ntitle: {title}\n\
             created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - src/**\n\
             blocked_by: [{blocked_by}]\ndone_criteria: |\n  {title}, and measured.\n\
             criteria_by: creator\nschema: 4\nversion: 1\n---\n\n{body}\n"
        ),
    );
}

fn adr(dir: &Path, id: &str, title: &str, status: &str, supersedes: Option<&str>) {
    let supersedes = supersedes
        .map(|s| format!("supersedes: {s}\n"))
        .unwrap_or_default();
    write(
        dir,
        id,
        format!(
            "---\nid: {id}\ntype: adr\nslug: example\ntitle: {title}\n\
             created: 2026-07-20T00:00:00Z\nstatus: {status}\nscope:\n  - src/**\n\
             constraint: |\n  {title}.\n{supersedes}schema: 4\nversion: 1\n---\n\nWhy.\n"
        ),
    );
}

/// A corpus with a succession of three ADRs and two quince tasks citing one
/// ADR in prose, one of them blocking a third task.
fn corpus(name: &str) -> PathBuf {
    let dir = scratch::dir(name);
    git(&dir, &["init", "-q", "-b", "main"]);
    ok(&dir, &["init"]);
    ok(&dir, &["config", "default_branch", "main"]);
    adr(
        &dir,
        RETIRED,
        "Huckleberry storage is one flat file",
        "superseded",
        None,
    );
    adr(
        &dir,
        MIDDLE,
        "Loganberry storage is a directory",
        "superseded",
        Some(RETIRED),
    );
    adr(
        &dir,
        HEAD,
        "Records live in a database",
        "accepted",
        Some(MIDDLE),
    );
    task(
        &dir,
        QUINCE,
        "The quince ledger is reconciled nightly",
        "",
        &format!("Explained by {PERSIMMON}, which nobody searches for."),
    );
    task(
        &dir,
        QUINCE_TWO,
        "The quince harvest is weighed",
        "",
        &format!("Also explained by ({PERSIMMON})."),
    );
    adr(&dir, PERSIMMON, "Persimmon wording", "accepted", None);
    task(
        &dir,
        APRICOT,
        "Apricots are counted",
        QUINCE,
        "Nothing cited here.",
    );
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/mod.rs"), "\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "seed"]);
    dir
}

/// The ranked rows of a page: the card heads, which start in the first column
/// with an identifier.
fn card_heads(page: &str) -> Vec<String> {
    page.lines()
        .take_while(|l| !l.starts_with("RELATED"))
        .filter(|l| l.starts_with("TASK-") || l.starts_with("ADR-") || l.starts_with("SPEC-"))
        .map(str::to_string)
        .collect()
}

/// The lines of the RELATED section, from its heading to the end of the page.
fn related_section(page: &str) -> Vec<String> {
    page.lines()
        .skip_while(|l| !l.starts_with("RELATED"))
        .map(str::to_string)
        .collect()
}

fn ids(v: &serde_yaml::Value) -> Vec<String> {
    v.as_sequence()
        .unwrap_or_else(|| panic!("an array: {v:?}"))
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// A superseded document is never served alone
// ---------------------------------------------------------------------------

/// A query matching only a retired ADR, two supersessions behind, returns the
/// accepted head of its succession, and the card names the retired one.
#[test]
fn a_query_matching_only_a_retired_adr_returns_its_successor_and_names_the_retired_one() {
    let dir = corpus("recall-links-retired");
    let page = ok(&dir, &["recall", "huckleberry"]);
    let heads = card_heads(&page);
    assert_eq!(heads.len(), 1, "one card, the head's: {page}");
    assert!(
        heads[0].starts_with(HEAD) && heads[0].contains("accepted"),
        "the accepted head of the succession is served: {page}"
    );
    assert!(
        !heads.iter().any(|h| h.starts_with(RETIRED)),
        "the retired document is never served alone: {page}"
    );
    let card: String = page
        .lines()
        .skip_while(|l| !l.starts_with(HEAD))
        .take_while(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        card.contains(&format!("replaces {RETIRED} superseded")),
        "the card says which retired document the query found: {card}"
    );

    let doc = parse(&ok(&dir, &["recall", "huckleberry", "--json"]));
    assert_eq!(ids(&doc["results"]), vec![HEAD.to_string()], "{doc:?}");
    let retired: Vec<String> = doc["results"][0]["retired"]
        .as_sequence()
        .expect("--json names the retired documents under retired")
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(retired, vec![RETIRED.to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

/// Two retired documents of one succession, both found, make one card: the
/// head is served once and names both.
#[test]
fn two_retired_documents_of_one_succession_are_one_card_naming_both() {
    let dir = corpus("recall-links-once");
    let doc = parse(&ok(
        &dir,
        &["recall", "huckleberry loganberry records", "--json"],
    ));
    assert_eq!(
        ids(&doc["results"]),
        vec![HEAD.to_string()],
        "the head once, whether found itself or through its predecessors: {doc:?}"
    );
    let retired: Vec<&str> = doc["results"][0]["retired"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(retired, vec![RETIRED, MIDDLE], "{doc:?}");
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Neighbours are listed apart, and never ranked
// ---------------------------------------------------------------------------

/// An entity sharing no term with the query and cited by a card appears under
/// RELATED, with the edge and the card, and never among the ranked rows.
#[test]
fn an_entity_cited_by_a_card_appears_under_related_and_not_in_the_ranking() {
    let dir = corpus("recall-links-related");
    let page = ok(&dir, &["recall", "quince"]);
    let heads = card_heads(&page);
    assert!(
        heads.iter().any(|h| h.starts_with(QUINCE)),
        "the quince task is a card: {page}"
    );
    assert!(
        !heads
            .iter()
            .any(|h| h.starts_with(PERSIMMON) || h.starts_with(APRICOT)),
        "an edge never ranks an entity: {page}"
    );
    let related = related_section(&page);
    assert!(!related.is_empty(), "a RELATED section: {page}");
    let text = related.join("\n");
    assert!(
        text.contains(PERSIMMON) && text.contains(&format!("named by {QUINCE} (cites)")),
        "the cited ADR, the edge and the card it hangs from: {page}"
    );
    assert!(
        text.contains(APRICOT) && text.contains(&format!("names {QUINCE} (blocked_by)")),
        "the task a card blocks, the edge pointing at the card: {page}"
    );
    // Named by two cards before one, whatever the identifiers say.
    let at = |id: &str| related.iter().position(|l| l.contains(id)).unwrap();
    assert!(
        at(PERSIMMON) < at(APRICOT),
        "ordered by how many cards name them first: {page}"
    );

    let doc = parse(&ok(&dir, &["recall", "quince", "--json"]));
    let ranked = ids(&doc["results"]);
    assert!(
        !ranked.contains(&PERSIMMON.to_string()) && !ranked.contains(&APRICOT.to_string()),
        "{ranked:?}"
    );
    let related = doc["related"]
        .as_sequence()
        .expect("--json carries the same under related");
    assert_eq!(
        ids(&doc["related"]),
        vec![PERSIMMON.to_string(), APRICOT.to_string()],
        "{related:?}"
    );
    let persimmon = &related[0];
    assert_eq!(persimmon["cards"].as_u64(), Some(2), "{persimmon:?}");
    assert_eq!(persimmon["binding"].as_bool(), Some(false), "{persimmon:?}");
    let links = persimmon["links"].as_sequence().unwrap();
    let mut seen: Vec<(String, String, String)> = links
        .iter()
        .map(|l| {
            (
                l["card"].as_str().unwrap().to_string(),
                l["edge"].as_str().unwrap().to_string(),
                l["direction"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (QUINCE.to_string(), "cites".to_string(), "out".to_string()),
            (
                QUINCE_TWO.to_string(),
                "cites".to_string(),
                "out".to_string()
            ),
        ]
    );
    let apricot = &related[1];
    assert_eq!(apricot["links"][0]["edge"].as_str(), Some("blocked_by"));
    assert_eq!(apricot["links"][0]["direction"].as_str(), Some("in"));
    let _ = fs::remove_dir_all(&dir);
}

/// A card is never repeated under RELATED, however it is linked to another.
#[test]
fn a_card_linked_to_another_card_is_not_listed_as_related() {
    let dir = corpus("recall-links-cards");
    // QUINCE blocks APRICOT; asking for both makes both cards.
    let doc = parse(&ok(&dir, &["recall", "quince apricots", "--json"]));
    let ranked = ids(&doc["results"]);
    assert!(ranked.contains(&APRICOT.to_string()), "{ranked:?}");
    assert!(
        !ids(&doc["related"]).contains(&APRICOT.to_string()),
        "{doc:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// The index is derived: a cold one answers the same bytes
// ---------------------------------------------------------------------------

#[test]
fn deleting_the_index_file_and_rerunning_prints_the_same_bytes() {
    let dir = corpus("recall-links-cold");
    let ank_dir = dir.join(".ank");
    for args in [
        vec!["recall", "quince", "huckleberry"],
        vec!["recall", "quince", "huckleberry", "--json"],
    ] {
        let warm = {
            ok(&dir, &args);
            ok(&dir, &args)
        };
        index_file::remove_all(&ank_dir);
        let cold = ok(&dir, &args);
        assert!(
            warm.contains("RELATED") || warm.contains("\"related\""),
            "{warm}"
        );
        assert_eq!(warm, cold, "a cold index printed other bytes for {args:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// An index file of this schema left in the shape of the previous one, with no
/// table of edges and the previous version in meta, is rebuilt by the next verb
/// and answers what a cold one does.
#[test]
fn an_index_of_the_previous_shape_is_rebuilt_and_answers_the_links() {
    let dir = corpus("recall-links-upgrade");
    let ank_dir = dir.join(".ank");
    let args = ["recall", "quince", "--json"];
    let cold = ok(&dir, &args);
    {
        let db = rusqlite::Connection::open(index_file::path(&ank_dir)).unwrap();
        db.execute_batch(&format!(
            "DROP TABLE edges; UPDATE meta SET value = '{}' WHERE key = 'schema_version';",
            index_file::schema() - 1
        ))
        .unwrap();
    }
    let upgraded = ok(&dir, &args);
    assert_eq!(cold, upgraded, "the old-shaped index was not rebuilt");
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// A cold rebuild carrying links stays linear, counted and never timed
// ---------------------------------------------------------------------------

/// Every task blocked by the one before it and citing the one before that in
/// prose, so each row writes two edges: twice the corpus executes about twice
/// the SQLite steps (ADR-cc65f1388a71), and two runs at one size count the
/// same number.
#[test]
fn a_cold_rebuild_with_links_costs_twice_as_much_for_twice_the_corpus() {
    fn cold_steps(tasks: usize, runs: usize) -> Vec<u64> {
        let dir = scratch::dir(&format!("recall-links-steps-{tasks}"));
        git(&dir, &["init", "-q", "-b", "main"]);
        ok(&dir, &["init"]);
        fs::create_dir_all(dir.join(".ank/entities")).unwrap();
        let id = |i: usize| format!("TASK-0000000{i:05x}");
        for i in 0..tasks {
            let blocked = if i > 0 { id(i - 1) } else { String::new() };
            let body = if i > 1 {
                format!("Cites {} in prose.", id(i - 2))
            } else {
                "Cites nothing.".to_string()
            };
            task(&dir, &id(i), &format!("Task number {i}"), &blocked, &body);
        }
        let counted = dir.join("steps");
        let out = (0..runs)
            .map(|_| {
                index_file::remove_all(&dir.join(".ank"));
                let _ = fs::remove_file(&counted);
                let out = spawn(ANK)
                    .args(["find", "--json"])
                    .current_dir(&dir)
                    .env("ANK_AGENT", AGENT)
                    .env("ANK_INDEX_STEPS", &counted)
                    .output()
                    .unwrap();
                assert_eq!(out.status.code(), Some(0));
                assert!(
                    String::from_utf8_lossy(&out.stdout).contains(&format!("\"total\":{tasks},")),
                    "the rebuild indexed the whole corpus"
                );
                fs::read_to_string(&counted)
                    .expect("a cold rebuild reports its steps")
                    .trim()
                    .parse()
                    .unwrap()
            })
            .collect();
        let _ = fs::remove_dir_all(&dir);
        out
    }

    const N: usize = 1000;
    let at_n = cold_steps(N, 2);
    let at_2n = cold_steps(2 * N, 1)[0];
    assert_eq!(at_n[0], at_n[1], "the count is not a count");
    let ratio = at_2n as f64 / at_n[0] as f64;
    eprintln!(
        "cold rebuild with links: {} steps at {N}, {at_2n} at {}, ratio {ratio:.3}",
        at_n[0],
        2 * N
    );
    assert!(
        ratio <= 2.5,
        "twice the corpus executed {ratio:.2} times the steps: not linear"
    );
}
