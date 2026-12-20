//! `status` and `find <word>` read the index rows of their answer, and not every
//! hot row (TASK-46cab6290288).
//!
//! Both verbs used to materialise every hot entity row and then count, search
//! or look up a title in what came back: the read grew one row per hot file
//! whatever the answer was. The binary now reports, into the file
//! `ANK_INDEX_ROWS` names, how many entity rows its queries returned, and on a
//! corpus of a few hundred entities that number is the size of the answer.
//!
//! The answers themselves must not move. The corpus is built so that the
//! orderings a query could get wrong are there to be got wrong: titles that
//! collide, so a search scores several rows alike and the identifier alone
//! orders them, and one creation instant shared by every task.

use crate::scratch;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const READER: &str = "reader@fixture";
const LIVE: &str = "2099-01-01T00:00:00Z";

/// Tasks, of which [`QUARRY`] carry the searched word in a title they share.
const TASKS: usize = 240;
/// The tasks titled `Quarry audit`, every seventh one up to this many.
const QUARRY: usize = 7;
/// Accepted ADRs; the even ones are scoped on `src/**`, the odd on `docs/**`.
const ACCEPTED: usize = 30;
/// Proposed ADRs, then proposed specs: the queue `status` counts.
const PROPOSED_ADRS: usize = 20;
const PROPOSED_SPECS: usize = 10;

/// The task the reader holds, and the two another agent holds.
const HELD: usize = 3;
const ELSEWHERE: [usize; 2] = [5, 14];

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("answer-rows-gitconfig");
        std::fs::write(
            &p,
            "[commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n[user]\n\tname = t\n\temail = t@example.com\n\
             [gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[core]\n\tautocrlf = false\n",
        )
        .unwrap();
        p
    })
    .as_path()
}

fn spawn(program: &str, dir: &Path) -> Command {
    let config = isolated_git_config();
    let root = scratch::root();
    let mut c = Command::new(program);
    c.env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_SYSTEM", config)
        .env("NO_COLOR", "1")
        .env("TMPDIR", root)
        .env("TMP", root)
        .env("TEMP", root)
        .env_remove("ANK_INDEX_ROWS")
        .env_remove("MSYS_NO_PATHCONV")
        .env_remove("MSYS2_ARG_CONV_EXCL")
        .current_dir(dir);
    c
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = spawn("git", dir).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn task_id(n: usize) -> String {
    format!("TASK-{n:012x}")
}

fn adr_id(n: usize) -> String {
    format!("ADR-{:012x}", 0xa000 + n)
}

fn spec_id(n: usize) -> String {
    format!("SPEC-{:012x}", 0xb000 + n)
}

fn task_title(n: usize) -> &'static str {
    if n.is_multiple_of(7) && n / 7 < QUARRY {
        "Quarry audit"
    } else {
        ["Ledger migration", "Ledger cleanup", "Parser rewrite"][n % 3]
    }
}

/// Writes a claim record straight onto its ref, the record `claim` writes.
fn seed_claim(dir: &Path, id: &str, holder: &str) {
    let record = format!(
        "state: claim\nholder: {holder}\ntask: {id}\nclaimed: 2026-07-28T00:00:00Z\n\
         expires: {LIVE}\ncriteria: abcdefabcdefabcd\nconstraints: abcdefabcdefabcd\n"
    );
    let mut child = spawn("git", dir)
        .args(["hash-object", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(record.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "hash-object failed");
    let blob = String::from_utf8_lossy(&out.stdout).trim().to_string();
    git(
        dir,
        &["update-ref", &format!("refs/ank/claims/{id}"), &blob],
    );
}

/// The corpus, committed, with the reader holding [`HELD`] and somebody else
/// holding the [`ELSEWHERE`] tasks.
fn corpus() -> PathBuf {
    let dir = scratch::dir("answer-rows");
    let ents = dir.join(".ank/entities");
    std::fs::create_dir_all(&ents).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(
        dir.join(".ank/config.yml"),
        "schema: 1\nclaim_ttl_max: 2h\ndefault_branch: main\n",
    )
    .unwrap();
    std::fs::write(dir.join(".gitignore"), ".ank/index.db*\n").unwrap();
    for p in ["src", "docs"] {
        std::fs::create_dir_all(dir.join(p)).unwrap();
        std::fs::write(dir.join(p).join("seed.md"), "seed\n").unwrap();
    }
    for n in 0..TASKS {
        let id = task_id(n);
        let title = task_title(n);
        std::fs::write(
            ents.join(format!("{id}.md")),
            format!(
                "---\nid: {id}\ntype: task\nslug: example\ntitle: {title}\n\
                 created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - src/**\n\
                 blocked_by: []\ndone_criteria: |\n  It works.\ncriteria_by: creator\n\
                 schema: 1\nversion: 1\n---\n\nFree body.\n"
            ),
        )
        .unwrap();
    }
    for n in 0..ACCEPTED + PROPOSED_ADRS {
        let id = adr_id(n);
        let (status, ratified) = if n < ACCEPTED {
            ("accepted", "ratified: abcdef123456\n")
        } else {
            ("proposed", "")
        };
        let scope = if n.is_multiple_of(2) {
            "src/**"
        } else {
            "docs/**"
        };
        std::fs::write(
            ents.join(format!("{id}.md")),
            format!(
                "---\nid: {id}\ntype: adr\nslug: example\ntitle: A ledger decision\n\
                 created: 2026-07-20T00:00:00Z\nstatus: {status}\nscope:\n  - {scope}\n\
                 constraint: |\n  Rule {n}.\n{ratified}schema: 1\nversion: 1\n---\n\nWhy.\n"
            ),
        )
        .unwrap();
    }
    for n in 0..PROPOSED_SPECS {
        let id = spec_id(n);
        std::fs::write(
            ents.join(format!("{id}.md")),
            format!(
                "---\nid: {id}\ntype: spec\nslug: a-document\ntitle: A ledger document\n\
                 created: 2026-08-01T00:00:00Z\nauthor: human:marie\nstatus: proposed\n\
                 scope:\n  - docs/**\nschema: 3\nversion: 1\n---\n\nThe document itself.\n"
            ),
        )
        .unwrap();
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "seed"]);
    seed_claim(&dir, &task_id(HELD), READER);
    for n in ELSEWHERE {
        seed_claim(&dir, &task_id(n), "someone@elsewhere");
    }
    dir
}

fn ank(dir: &Path, agent: &str, args: &[&str], rows: Option<&Path>) -> Output {
    let mut c = spawn(ANK, dir);
    c.args(args).env("ANK_AGENT", agent);
    if let Some(p) = rows {
        c.env("ANK_INDEX_ROWS", p);
    }
    let out = c.output().unwrap();
    let code = out.status.code().unwrap();
    assert!(
        code == 0 || code == 8,
        "ank {args:?} exited {code}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// The entity rows one warm run of `args` read from the index.
fn rows_read(dir: &Path, agent: &str, args: &[&str]) -> u64 {
    // Warm first: the index is built and the verdict `status` keys on is
    // remembered, so what is counted is the verb's own reading and not the
    // check a cold verdict pays for.
    ank(dir, agent, args, None);
    let file = dir.join(format!("rows-{}", args.join("-")));
    let _ = std::fs::remove_file(&file);
    ank(dir, agent, args, Some(&file));
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("ank {args:?} wrote no row count to {}: {e}", file.display()));
    text.trim()
        .parse()
        .unwrap_or_else(|_| panic!("not a count: {text:?}"))
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn status_and_find_word_read_the_rows_of_their_answer_and_not_the_corpus() {
    let dir = corpus();
    let hot = TASKS + ACCEPTED + PROPOSED_ADRS + PROPOSED_SPECS;

    // Holding a claim: the held task, the two titles of what is held
    // elsewhere, the accepted ADRs the perimeter is judged against, and the
    // one row of the queue's count, which the perimeter does not decide.
    let status = rows_read(&dir, READER, &["status"]);
    let expected = 1 + ELSEWHERE.len() + ACCEPTED + 1;
    assert_eq!(
        status, expected as u64,
        "status read {status} entity rows of a hot corpus of {hot}"
    );
    assert_eq!(
        rows_read(&dir, READER, &["status", "--json"]),
        expected as u64
    );

    // With no claim the perimeter is the repository and both counts are one
    // row each, beside the three titles of what others hold.
    let free = rows_read(&dir, "nobody@fixture", &["status"]);
    assert_eq!(
        free,
        (ELSEWHERE.len() + 1 + 2) as u64,
        "a claimless status read {free} entity rows of {hot}"
    );

    // The hits, and the three claimed tasks whose scopes `--free` and the
    // markers are judged by.
    let found = rows_read(&dir, READER, &["find", "quarry"]);
    assert_eq!(
        found,
        (QUARRY + 3) as u64,
        "find quarry read {found} entity rows of {hot}"
    );
    // And a revision row for each hit, which carries no entry.
    let json = rows_read(&dir, READER, &["find", "quarry", "--json"]);
    assert_eq!(json, (2 * QUARRY + 3) as u64);

    // `find --json` lists every entity, by definition, and reads them all.
    let all = rows_read(&dir, READER, &["find", "--json"]);
    assert!(
        all >= hot as u64,
        "find --json read {all} rows and lists {hot}"
    );
}

#[test]
fn status_and_find_word_answer_what_they_answered_over_a_generated_corpus() {
    let dir = corpus();

    let held = stdout(&ank(&dir, READER, &["status", "--json"], None));
    // Under the claim, the accepted ADRs scoped on `src/**`: the even half.
    assert!(held.contains("\"constraints\":15,"), "{held}");
    assert!(held.contains("\"queue\":30,"), "{held}");
    assert!(
        held.contains(&format!("\"claim\":{{\"id\":\"{}\"", task_id(HELD))),
        "{held}"
    );
    for n in ELSEWHERE {
        assert!(
            held.contains(&format!(
                "{{\"id\":\"{}\",\"title\":\"{}\",\"holder\":\"someone@elsewhere\"",
                task_id(n),
                task_title(n)
            )),
            "{held}"
        );
    }
    let human = stdout(&ank(&dir, READER, &["status"], None));
    assert!(human.contains("15 constraint(s)"), "{human}");
    assert!(human.contains("queue 30 proposal(s)"), "{human}");
    assert!(
        human.contains(&format!("{} Parser rewrite (someone@elsewhere", task_id(5))),
        "{human}"
    );
    assert!(
        human.contains(&format!("{} Quarry audit (someone@elsewhere", task_id(14))),
        "{human}"
    );

    let free = stdout(&ank(&dir, "nobody@fixture", &["status", "--json"], None));
    assert!(free.contains("\"claim\":null,"), "{free}");
    assert!(free.contains("\"constraints\":30,"), "{free}");
    assert!(free.contains("\"queue\":30,"), "{free}");
    assert!(
        free.contains(&format!(
            "{{\"id\":\"{}\",\"title\":\"Ledger migration\",\"holder\":\"{READER}\"",
            task_id(HELD)
        )),
        "{free}"
    );

    // Seven rows scoring alike: the identifier orders them, ascending.
    let json = stdout(&ank(&dir, READER, &["find", "quarry", "--json"], None));
    let ids: Vec<&str> = json
        .split("{\"id\":\"")
        .skip(1)
        .map(|s| s.split('"').next().unwrap())
        .collect();
    let expected: Vec<String> = (0..QUARRY).map(|k| task_id(7 * k)).collect();
    assert_eq!(ids, expected, "{json}");
    assert!(
        json.contains("\"total\":7,\"shown\":7,\"hidden\":0,"),
        "{json}"
    );
    assert!(
        json.contains(&format!(
            "{{\"id\":\"{}\",\"kind\":\"task\",\"status\":\"open\",\"state\":\"claimed:someone@elsewhere\"",
            task_id(14)
        )),
        "{json}"
    );
    // Every revision is a sha256 of the entity's own file: 64 hex digits.
    assert_eq!(json.matches("\"revision\":\"").count(), QUARRY);
    for part in json.split("\"revision\":\"").skip(1) {
        let rev = part.split('"').next().unwrap();
        assert!(
            rev.len() == 64 && rev.chars().all(|c| c.is_ascii_hexdigit()),
            "{json}"
        );
    }

    // `--free` keeps none: the claimed hit is not free, and the six others
    // share `src/**` with a live claim, which `hidden` counts.
    let free_hits = stdout(&ank(
        &dir,
        READER,
        &["find", "quarry", "--free", "--json"],
        None,
    ));
    assert!(
        free_hits.contains("\"total\":0,\"shown\":0,\"hidden\":6,"),
        "{free_hits}"
    );
}
