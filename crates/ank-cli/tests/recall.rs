//! `ank recall`: a question put in words, answered by an OR of its terms ranked
//! by bm25 over the index `find` already reads, several formulations fused by
//! rank, and every line saying that nothing in it binds (ADR-62243a3a8ab5,
//! TASK-a510c7672b73).
//!
//! **Through the binary**, every clause: what the criterion says about recall is
//! said about the process a caller runs, and the read-only half of it is
//! measured on disk and in `refs/ank/` before and after, never read off the code.

use crate::scratch;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@recall";

/// Titled and worded so that a question about the index finds it.
const INDEX_TASK: &str = "TASK-000000000001";
/// About claims, and nothing about the index.
const CLAIM_TASK: &str = "TASK-000000000002";
/// The task a held claim takes, scoped where the ADR binds.
const HELD_TASK: &str = "TASK-000000000003";
/// An accepted decision binding `src/claim/**`, so `context` serves it to the
/// holder of HELD_TASK.
const CLAIM_ADR: &str = "ADR-000000000004";
/// Archived: found only with `--all`.
const ARCHIVED_TASK: &str = "TASK-000000000005";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("recall-gitconfig");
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
        .env_remove("ANK_PERMISSIONS_ENFORCE");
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

fn ank_as(dir: &Path, who: &str, args: &[&str]) -> Output {
    spawn(ANK)
        .args(args)
        .current_dir(dir)
        .env("ANK_AGENT", who)
        .output()
        .expect("the binary runs")
}

fn ank(dir: &Path, args: &[&str]) -> Output {
    ank_as(dir, AGENT, args)
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = ank(dir, args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "ank {args:?}: {}{}",
        stdout(&out),
        stderr(&out)
    );
    stdout(&out)
}

/// A JSON document, read by the YAML parser the suite already links: JSON is
/// YAML, and a second parser would be a crate in Cargo.lock.
fn parse(json: &str) -> serde_yaml::Value {
    serde_yaml::from_str(json).unwrap_or_else(|e| panic!("{e}: {json}"))
}

fn strings(v: &serde_yaml::Value) -> Vec<String> {
    v.as_sequence()
        .unwrap_or_else(|| panic!("an array: {v:?}"))
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect()
}

fn task(dir: &Path, id: &str, title: &str, criteria: &str, scope: &str) {
    fs::write(
        dir.join(".ank/entities").join(format!("{id}.md")),
        format!(
            "---\nid: {id}\ntype: task\nslug: example\ntitle: {title}\n\
             created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - {scope}\n\
             blocked_by: []\ndone_criteria: |\n  {criteria}\n\
             criteria_by: creator\nschema: 4\nversion: 1\n---\n\nFree body.\n"
        ),
    )
    .unwrap();
}

fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "seed"]);
}

/// A corpus made by `ank init`, with the entities this file asks questions of.
fn corpus(name: &str) -> PathBuf {
    let dir = scratch::dir(name);
    git(&dir, &["init", "-q", "-b", "main"]);
    ok(&dir, &["init"]);
    ok(&dir, &["config", "default_branch", "main"]);
    task(
        &dir,
        INDEX_TASK,
        "The index rebuilds an entity whose file hash diverged",
        "A file whose content hash moved is reindexed on open.",
        "src/index/**",
    );
    task(
        &dir,
        CLAIM_TASK,
        "Claims live in git refs",
        "A claim is a ref under refs/ank/claims and never a field of a file.",
        "src/claim/**",
    );
    task(
        &dir,
        HELD_TASK,
        "Release hands a claim back",
        "release removes the claim ref and logs the reason.",
        "src/claim/**",
    );
    fs::write(
        dir.join(".ank/entities").join(format!("{CLAIM_ADR}.md")),
        format!(
            "---\nid: {CLAIM_ADR}\ntype: adr\nslug: example\ntitle: Claims are refs and never fields\n\
             created: 2026-07-20T00:00:00Z\nstatus: proposed\nscope:\n  - src/claim/**\n\
             constraint: |\n  A claim lives in a git ref and never in an entity file.\n\
             schema: 4\nversion: 1\n---\n\nWhy.\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(dir.join(".ank/archive/entities")).unwrap();
    fs::write(
        dir.join(".ank/archive/entities")
            .join(format!("{ARCHIVED_TASK}.md")),
        format!(
            "---\nid: {ARCHIVED_TASK}\ntype: task\nslug: example\ntitle: Huckleberry storage was retired\n\
             created: 2026-07-01T00:00:00Z\nstatus: done\nscope:\n  - src/old/**\n\
             blocked_by: []\ndone_criteria: |\n  The huckleberry store is gone.\n\
             criteria_by: creator\nschema: 4\nversion: 1\n---\n\nFree body.\n"
        ),
    )
    .unwrap();
    for d in ["src/index", "src/claim", "src/old"] {
        fs::create_dir_all(dir.join(d)).unwrap();
        fs::write(dir.join(d).join("mod.rs"), "\n").unwrap();
    }
    commit(&dir);
    dir
}

/// The same corpus with CLAIM_ADR ratified, so a claim on HELD_TASK is served
/// it by `context`.
fn corpus_with_a_binding_adr(name: &str) -> PathBuf {
    let dir = corpus(name);
    let out = ank_as(&dir, "human:jean", &["accept", CLAIM_ADR]);
    assert_eq!(out.status.code(), Some(0), "accept: {}", stderr(&out));
    commit(&dir);
    dir
}

/// Every file under `dir`, with its bytes.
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

// ---------------------------------------------------------------------------
// The question and what find answers to it
// ---------------------------------------------------------------------------

/// A natural-language question finds the entity, where the same words given to
/// find, an AND of prefixes, find nothing.
#[test]
fn a_question_in_words_finds_what_find_given_the_same_words_does_not() {
    let dir = corpus("recall-question");
    let question = "why is the index rebuilt when a hash changes";
    let found = ok(&dir, &["find", question]);
    assert!(
        !found.contains(INDEX_TASK) && found.contains("no match"),
        "find narrows with every word and was expected to find nothing: {found}"
    );
    let recalled = ok(&dir, &["recall", question]);
    assert!(
        recalled.contains(INDEX_TASK),
        "recall is an OR of the question's terms: {recalled}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The first line says nothing below binds and names context as what binds;
/// each card names the identifier, kind, status, title, the terms that matched
/// and in which column, the formulation that found it, and an excerpt.
#[test]
fn the_page_opens_on_what_binds_and_every_card_says_what_matched_where() {
    let dir = corpus("recall-card");
    let page = ok(&dir, &["recall", "index hash", "claims in refs"]);
    let first = page.lines().next().unwrap_or_default();
    assert!(
        first.contains("nothing below binds") && first.contains("ank context"),
        "the first line is the plane: {page}"
    );
    let card: Vec<&str> = page
        .lines()
        .skip_while(|l| !l.starts_with(INDEX_TASK))
        .take_while(|l| !l.is_empty())
        .collect();
    assert!(!card.is_empty(), "a card for {INDEX_TASK}: {page}");
    let head = card[0];
    assert!(
        head.contains("task")
            && head.contains("open")
            && head.contains("The index rebuilds an entity whose file hash diverged"),
        "identifier, kind, status and title on the card's first line: {head}"
    );
    let rest = card[1..].join("\n");
    assert!(
        rest.contains("hash (title, criteria)") && rest.contains("index (title)"),
        "each term that matched, with its columns: {rest}"
    );
    assert!(
        rest.contains("found by #1") && !rest.contains("#2"),
        "the formulation that found it: {rest}"
    );
    assert!(
        rest.contains("content hash moved is reindexed"),
        "an excerpt of the matched text: {rest}"
    );
    let claim_card: String = page
        .lines()
        .skip_while(|l| !l.starts_with(CLAIM_TASK))
        .take_while(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        claim_card.contains("found by #2"),
        "the second formulation found the claim task: {page}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Stop words are stripped: a formulation of stop words alone is left empty
/// and finds nothing, and says so.
#[test]
fn a_formulation_of_stop_words_alone_finds_nothing() {
    let dir = corpus("recall-stop");
    let page = ok(&dir, &["recall", "why is it the one of them"]);
    assert!(
        !page.contains("TASK-") && !page.contains("ADR-") && page.contains("no match"),
        "stop words are not searched: {page}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Without a query, and without --task, the call is refused with the command
/// that works.
#[test]
fn recall_with_no_query_is_refused_with_the_command_that_works() {
    let dir = corpus("recall-empty");
    let out = ank(&dir, &["recall"]);
    assert_eq!(out.status.code(), Some(7), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("ank recall \"") && stderr(&out).contains("--task"),
        "the refusal names the command that works: {}",
        stderr(&out)
    );
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Fusion
// ---------------------------------------------------------------------------

/// Reciprocal rank fusion: an entity found by two formulations outranks one
/// found first by a single formulation, ties break on the identifier, and two
/// runs print the same bytes.
#[test]
fn formulations_are_fused_by_rank_and_two_runs_print_one_order() {
    let dir = corpus("recall-fuse");
    // `claim` reaches CLAIM_TASK, HELD_TASK and the ADR; `refs` reaches
    // CLAIM_TASK alone (and HELD_TASK's criterion, "claim ref", says `ref`).
    let a = ok(&dir, &["recall", "claim", "refs"]);
    let b = ok(&dir, &["recall", "claim", "refs"]);
    assert_eq!(a, b, "two runs print the same bytes");
    let order: Vec<&str> = a
        .lines()
        .filter(|l| l.starts_with("TASK-") || l.starts_with("ADR-"))
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        order.first().copied(),
        Some(CLAIM_TASK),
        "found by both formulations, first: {a}"
    );
    let json = ok(&dir, &["recall", "claim", "refs", "--json"]);
    let doc = parse(&json);
    let rows = doc["results"].as_sequence().unwrap();
    let ranks: Vec<u64> = rows.iter().map(|r| r["rank"].as_u64().unwrap()).collect();
    assert_eq!(ranks, (1..=rows.len() as u64).collect::<Vec<_>>(), "{json}");
    for pair in rows.windows(2) {
        let (x, y) = (&pair[0], &pair[1]);
        let (sx, sy) = (x["score"].as_u64().unwrap(), y["score"].as_u64().unwrap());
        assert!(sx >= sy, "fused scores descend: {json}");
        if sx == sy {
            assert!(
                x["id"].as_str() < y["id"].as_str(),
                "ties break on the identifier: {json}"
            );
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// --json
// ---------------------------------------------------------------------------

#[test]
fn the_json_document_says_it_is_informative_and_every_row_that_it_binds_nothing() {
    let dir = corpus("recall-json");
    let json = ok(&dir, &["recall", "index file hash", "--json"]);
    let doc = parse(&json);
    assert_eq!(doc["plane"].as_str(), Some("informative"), "{json}");
    assert_eq!(doc["binding"].as_bool(), Some(false), "{json}");
    let rows = doc["results"].as_sequence().unwrap();
    assert!(!rows.is_empty(), "{json}");
    for r in rows {
        assert_eq!(r["binding"].as_bool(), Some(false), "{json}");
        assert!(r["rank"].as_u64().is_some(), "{json}");
        assert!(r["score"].as_u64().is_some(), "{json}");
        let matched = r["matched"].as_sequence().unwrap();
        assert!(!matched.is_empty(), "{json}");
        for m in matched {
            assert!(
                m["term"].is_string() && m["columns"].is_sequence(),
                "{json}"
            );
        }
    }
    let first = &rows[0];
    assert_eq!(first["id"].as_str(), Some(INDEX_TASK), "{json}");
    assert_eq!(
        first["found_by"][0]["formulation"].as_u64(),
        Some(1),
        "{json}"
    );
    assert_eq!(
        strings(&doc["formulations"][0]["terms"]),
        ["index", "file", "hash"],
        "{json}"
    );
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Flags
// ---------------------------------------------------------------------------

/// --task takes the task's title and criterion as the one formulation, with
/// identifiers removed.
#[test]
fn task_takes_the_title_and_criterion_as_the_formulation_without_identifiers() {
    let dir = corpus("recall-task");
    let json = ok(&dir, &["recall", "--task", HELD_TASK, "--json"]);
    let doc = parse(&json);
    let terms = strings(&doc["formulations"][0]["terms"]);
    assert_eq!(
        doc["formulations"].as_sequence().unwrap().len(),
        1,
        "{json}"
    );
    for want in [
        "release", "hands", "claim", "removes", "ref", "logs", "reason",
    ] {
        assert!(terms.contains(&want.to_string()), "{want} in {terms:?}");
    }
    let page = ok(&dir, &["recall", "--task", CLAIM_TASK, "--json"]);
    let doc = parse(&page);
    let text = doc["formulations"][0]["text"].as_str().unwrap();
    assert!(text.contains("Claims live in git refs"), "{page}");
    let with_id = {
        task(
            &dir,
            "TASK-000000000009",
            "Follow up on TASK-000000000001 and ADR-000000000004",
            "As TASK-000000000001 says.",
            "src/index/**",
        );
        ok(&dir, &["recall", "--task", "TASK-000000000009", "--json"])
    };
    let doc = parse(&with_id);
    let terms = strings(&doc["formulations"][0]["terms"]).join(" ");
    assert!(
        !terms.contains("000000000001") && !terms.contains("adr") && !terms.contains("task"),
        "identifiers are removed: {terms}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scope_keeps_what_meets_the_path_and_limit_sets_the_rows() {
    let dir = corpus("recall-scope");
    let page = ok(
        &dir,
        &["recall", "claim index hash", "--scope", "src/index"],
    );
    assert!(page.contains(INDEX_TASK), "{page}");
    assert!(!page.contains(CLAIM_TASK), "{page}");
    let json = ok(
        &dir,
        &["recall", "claim index hash refs", "--limit", "1", "--json"],
    );
    let doc = parse(&json);
    assert_eq!(doc["results"].as_sequence().unwrap().len(), 1, "{json}");
    assert_eq!(doc["shown"].as_u64(), Some(1), "{json}");
    assert!(doc["total"].as_u64().unwrap() > 1, "{json}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_archive_is_read_with_all_and_only_then() {
    let dir = corpus("recall-all");
    let page = ok(&dir, &["recall", "huckleberry"]);
    assert!(!page.contains(ARCHIVED_TASK), "{page}");
    let page = ok(&dir, &["recall", "huckleberry", "--all"]);
    assert!(page.contains(ARCHIVED_TASK), "{page}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn peers_adds_each_declared_peers_rows_addressed_by_the_peer() {
    let base = scratch::dir("recall-peers");
    let peer = base.join("b");
    fs::create_dir_all(&peer).unwrap();
    git(&peer, &["init", "-q", "-b", "main"]);
    ok(&peer, &["init"]);
    ok(&peer, &["config", "default_branch", "main"]);
    task(
        &peer,
        "TASK-0000000000bb",
        "The peer keeps a huckleberry ledger",
        "The ledger is kept.",
        "src/**",
    );
    commit(&peer);
    let a = base.join("a");
    fs::create_dir_all(&a).unwrap();
    git(&a, &["init", "-q", "-b", "main"]);
    ok(&a, &["init"]);
    ok(&a, &["config", "default_branch", "main"]);
    ok(&a, &["config", "peers.bb", "../b"]);
    commit(&a);
    let page = ok(&a, &["recall", "huckleberry ledger"]);
    assert!(!page.contains("TASK-0000000000bb"), "{page}");
    let page = ok(&a, &["recall", "huckleberry ledger", "--peers"]);
    assert!(page.contains("TASK-0000000000bb@bb"), "{page}");
    let json = ok(&a, &["recall", "huckleberry ledger", "--peers", "--json"]);
    let doc = parse(&json);
    assert_eq!(doc["results"][0]["peer"].as_str(), Some("bb"), "{json}");
    let _ = fs::remove_dir_all(&base);
}

/// The page fits context_budget and a cut says how many rows there were.
#[test]
fn the_page_fits_the_budget_and_announces_the_cut_with_the_total() {
    let dir = corpus("recall-budget");
    for i in 0..12 {
        task(
            &dir,
            &format!("TASK-0000000001{i:02}"),
            &format!("Quince number {i} of a long series of quince tasks"),
            "The quince is measured, weighed and recorded in the quince ledger.",
            "src/index/**",
        );
    }
    ok(&dir, &["config", "context_budget", "600"]);
    let page = ok(&dir, &["recall", "quince", "--limit", "12"]);
    let cards = page.lines().filter(|l| l.starts_with("TASK-")).count();
    assert!(cards >= 1 && cards < 12, "{page}");
    assert!(
        page.contains(&format!("+{} more of 12", 12 - cards)),
        "a cut is announced with the total: {page}"
    );
    assert!(
        page.len() <= 600 + 400,
        "the page stays near the budget: {page}"
    );
    let json = ok(&dir, &["recall", "quince", "--limit", "12", "--json"]);
    let doc = parse(&json);
    assert_eq!(
        doc["results"].as_sequence().unwrap().len(),
        12,
        "--json is whole"
    );
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Under a claim
// ---------------------------------------------------------------------------

/// An ADR context already serves the holder is listed apart and not ranked.
#[test]
fn under_a_claim_an_adr_context_serves_is_listed_apart_and_not_ranked() {
    let dir = corpus_with_a_binding_adr("recall-held");
    let context_before = ok(&dir, &["context"]);
    assert!(
        !context_before.contains("DONE_CRITERIA"),
        "{context_before}"
    );
    let page = ok(&dir, &["recall", "claim refs never fields"]);
    assert!(
        page.lines().any(|l| l.starts_with(CLAIM_ADR)),
        "with no claim the ADR is ranked like anything else: {page}"
    );
    ok(&dir, &["claim", HELD_TASK]);
    let context = ok(&dir, &["context"]);
    assert!(context.contains("ADR-0000"), "context serves it: {context}");
    let json = ok(&dir, &["recall", "claim refs never fields", "--json"]);
    let doc = parse(&json);
    let ranked: Vec<&str> = doc["results"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(!ranked.contains(&CLAIM_ADR), "{json}");
    assert_eq!(doc["served"][0]["id"].as_str(), Some(CLAIM_ADR), "{json}");
    let page = ok(&dir, &["recall", "claim refs never fields"]);
    let apart = page
        .lines()
        .skip_while(|l| !l.contains("ank context already serves"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        apart.contains(CLAIM_ADR),
        "the section apart names it: {page}"
    );
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Read-only, measured
// ---------------------------------------------------------------------------

/// The refs under refs/ank/, the bytes under .ank/entities and .ank/archive,
/// and the frozen hashes of a held claim are the same before and after.
#[test]
fn recall_writes_no_ref_no_entity_byte_and_no_frozen_hash() {
    let dir = corpus_with_a_binding_adr("recall-readonly");
    ok(&dir, &["claim", HELD_TASK]);
    let refs_before = refs(&dir);
    let entities_before = snapshot(&dir.join(".ank/entities"));
    let archive_before = snapshot(&dir.join(".ank/archive"));
    assert!(
        refs_before.contains("refs/ank/claims/"),
        "a claim is held: {refs_before}"
    );
    let count_before = refs_before.lines().count();
    for args in [
        &["recall", "claim refs never fields"][..],
        &["recall", "claim", "index hash", "--json"][..],
        &["recall", "--task", HELD_TASK][..],
        &["recall", "huckleberry", "--all", "--json"][..],
    ] {
        ok(&dir, args);
    }
    let refs_after = refs(&dir);
    assert_eq!(count_before, refs_after.lines().count(), "the ref count");
    assert_eq!(
        refs_before, refs_after,
        "every ref, the held claim's record and so its frozen hashes included"
    );
    assert_eq!(entities_before, snapshot(&dir.join(".ank/entities")));
    assert_eq!(archive_before, snapshot(&dir.join(".ank/archive")));
    let _ = fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// The surface
// ---------------------------------------------------------------------------

#[test]
fn help_lists_recall_and_its_page_declares_its_flags() {
    let dir = corpus("recall-help");
    let listing = ok(&dir, &["help"]);
    assert!(
        listing.lines().any(|l| l.starts_with("ank recall")),
        "{listing}"
    );
    let page = ok(&dir, &["help", "recall"]);
    for flag in ["--task", "--scope", "--all", "--peers", "--limit"] {
        assert!(page.contains(flag), "{flag}: {page}");
    }
    let json = ok(&dir, &["help", "--json"]);
    let doc = parse(&json);
    let recall = doc["verbs"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|v| v["name"].as_str() == Some("recall"))
        .expect("help --json carries recall");
    assert_eq!(recall["writes"].as_str(), Some("nothing"), "{json}");
    let _ = fs::remove_dir_all(&dir);
}

/// ank mcp serves recall with no code of its own: one tools/call through the
/// binary answers the document the CLI answers.
#[test]
fn mcp_serves_recall_through_the_same_dispatch() {
    let dir = corpus("recall-mcp");
    let mut child = spawn(ANK)
        .args(["mcp"])
        .current_dir(&dir)
        .env("ANK_AGENT", AGENT)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().unwrap();
        for line in [
            r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ank_recall","arguments":{"arguments":["why is the index rebuilt"]}}}"#,
        ] {
            writeln!(stdin, "{line}").unwrap();
        }
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let said = stdout(&out);
    let reply = said
        .lines()
        .find(|l| l.contains("\"id\":1"))
        .unwrap_or_else(|| panic!("no reply to the call: {said}{}", stderr(&out)));
    assert!(
        reply.contains(INDEX_TASK) && reply.contains("informative"),
        "{reply}"
    );
    let _ = fs::remove_dir_all(&dir);
}
