//! `ank mcp` through the binary (TASK-e655d28c83cb, ADR-fd98f4bc6dea).
//!
//! Driven as a process rather than called as a function, for the reason the
//! CLI's own golden harness gives and CLAUDE.md states as a rule: what a
//! protocol promises is what leaves the process. A test that called
//! `tools::list()` would prove the function and not the surface, and the surface
//! is what a client without a shell talks to.
//!
//! **It lives in `ank-cli` now, and the move is the task.** The suite used to
//! sit in `crates/ank-mcp` and spawn `ank-mcp`, because there was a second
//! executable to spawn. There is not: the surface is a verb, `crates/ank-mcp` is
//! a library linked into the one binary, and `CARGO_BIN_EXE_ank` is defined only
//! for the package that declares that binary -- which is the same mechanical
//! reason `tests/tui.rs` gives for sitting here. A suite that could not name the
//! binary would be back to testing the function instead of the process.
//!
//! Three claims about the surface are asserted here and all three come from the
//! table rather than from a list written beside it. The advertised tools
//! **equal** `COMMANDS`, so
//! a verb added there reaches this surface with no edit in this crate and a verb
//! removed stops being advertised. A refused call carries **the code the table
//! declares for that refusal**, read out of `spec.refuses` rather than typed as
//! a number, so the assertion cannot drift from what `ank help --json`
//! publishes. And the document a call answers with is **the document the binary
//! prints**, compared against a direct run of the same verb, because the whole
//! of what the fold left alone is that a call is still a run of `ank`.
//!
//! A fourth claim is about a number rather than about the table: the version a
//! client is told, and the one in the identity a claim is written under, is the
//! one `ank --version` prints (TASK-ae64d1c5678d). It is read out of the process
//! for the same reason everything else here is.

use crate::scratch;

use ank_contract::{ExitCode, COMMANDS};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ANK: &str = env!("CARGO_BIN_EXE_ank");

/// A corpus with one task, built through the binary rather than by writing files.
fn corpus() -> PathBuf {
    corpus_titled("A task to find", None)
}

/// The same, with the task's title chosen and the reader's home named.
///
/// Both are what the multi-corpus suite needs and no other test does. A title
/// tells two corpora apart in an answer, which is how "neither names the other's
/// task" is asserted on content rather than on an id alone; a home is what makes
/// the reader's declarations the test's and not the machine's.
fn corpus_titled(title: &str, home: Option<&Path>) -> PathBuf {
    let root = scratch::dir("corpus");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();

    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&root)
            .output()
            .expect("git is a hard dependency of this repository");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.email", "test@ank.local"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "commit.gpgsign", "false"]);
    // Maintenance off, because git is otherwise free to repack a fixture
    // between two reads of it (TASK-fc6bef21e268).
    git(&["config", "gc.auto", "0"]);
    git(&["config", "maintenance.auto", "false"]);

    let run = |args: &[&str]| {
        let out = ank_at(&root, home, args);
        assert!(
            out.status.success(),
            "ank {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init"]);
    run(&["config", "default_branch", "main"]);
    run(&[
        "new",
        "task",
        "--title",
        title,
        "--scope",
        "src/**",
        "--criteria",
        "A verifiable criterion.",
    ]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "a corpus"]);
    root
}

/// The binary, run directly, in the corpus and under the identity the server
/// gives its own children.
///
/// The environment matters here rather than being incidental: what the direct
/// run is for is comparing a document byte for byte against the one that came
/// back through the surface, and a call that ran under another identity or from
/// another directory would be a different call.
fn ank(repo: &Path, args: &[&str]) -> std::process::Output {
    ank_at(repo, None, args)
}

/// The same run, with the reader's home named.
///
/// `None` leaves the machine's, which is what every single-corpus test wants:
/// the corpora it builds are keyed on root commits nobody has declared anywhere,
/// so the reader's real map answers nothing about them either way.
fn ank_at(repo: &Path, home: Option<&Path>, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(ANK);
    cmd.args(args)
        .current_dir(repo)
        .env("ANK_AGENT", "test@ank.local");
    if let Some(home) = home {
        let (key, value) = reader_home(home);
        cmd.env(key, value);
    }
    cmd.output().expect("the binary must have been built")
}

/// The environment variable that names where a reader's declarations live, and
/// the value to give it for `home`.
///
/// The rule is `ank_contract::events::user_dir`'s, read from the outside: this
/// is a test of the file the surface actually opens, so it must name it the way
/// the surface resolves it and not the way one platform spells it.
fn reader_home(home: &Path) -> (&'static str, PathBuf) {
    match cfg!(windows) {
        true => ("APPDATA", home.to_path_buf()),
        false => ("XDG_CONFIG_HOME", home.to_path_buf()),
    }
}

/// Sends every request, closes stdin, and returns the reply lines in order.
///
/// **No `ANK_BIN` and no path to an `ank` beside anything.** The server is the
/// binary, so the process a call runs is the process under test by construction
/// -- which is what the verb bought over the sibling that had to go looking
/// (ADR-fd98f4bc6dea).
fn talk(repo: &Path, requests: &[&str]) -> Vec<String> {
    talk_at(repo, None, requests)
}

/// The same session, with the reader's home named: one server, addressed with
/// one corpus at startup, reaching whatever that home declares and nothing else.
fn talk_at(repo: &Path, home: Option<&Path>, requests: &[&str]) -> Vec<String> {
    let mut cmd = Command::new(ANK);
    cmd.arg("mcp")
        .arg("--repo")
        .arg(repo)
        .env("ANK_AGENT", "test@ank.local")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(home) = home {
        let (key, value) = reader_home(home);
        cmd.env(key, value);
    }
    let mut child = cmd.spawn().expect("the binary must have been built");
    {
        let stdin = child.stdin.as_mut().expect("piped");
        for request in requests {
            writeln!(stdin, "{request}").expect("the server must accept a request");
        }
    }
    let out = child.wait_with_output().expect("the server must finish");
    assert!(
        out.status.success(),
        "the server exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
        .collect()
}

/// A session under no named identity, which is the only way to see the one the
/// server gives itself.
///
/// `ANK_AGENT` is *removed* rather than left alone: every other session here
/// sets it, and a machine that happened to have it exported would otherwise
/// make the typed identity untestable exactly where it matters -- an agent's
/// own shell, which is where this suite runs.
fn talk_unnamed(repo: &Path, requests: &[&str]) -> Vec<String> {
    let mut child = Command::new(ANK)
        .arg("mcp")
        .arg("--repo")
        .arg(repo)
        .env_remove("ANK_AGENT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary must have been built");
    {
        let stdin = child.stdin.as_mut().expect("piped");
        for request in requests {
            writeln!(stdin, "{request}").expect("the server must accept a request");
        }
    }
    let out = child.wait_with_output().expect("the server must finish");
    assert!(
        out.status.success(),
        "the server exited {:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
        .collect()
}

/// A crude field read, deliberately: pulling one value out of a reply needs no
/// parser, and a parser here would be a second reading of the surface under test.
fn field(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let rest = rest.trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        return Some(stripped[..end].to_string());
    }
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

/// The version out of `serverInfo`, and not merely the first `"version"` in the
/// reply.
///
/// [`field`] would find the right one today, since `protocolVersion` is spelled
/// with a capital and nothing else in the handshake carries the key. That is a
/// fact about how the reply is written rather than about what is being asserted,
/// so the object is sliced first: a key added above it must not quietly turn
/// this into a test of something else.
fn server_info_version(reply: &str) -> Option<String> {
    let at = reply.find("\"serverInfo\"")?;
    field(&reply[at..], "version")
}

/// A fragment as it reads once the surface has escaped a document into a `text`
/// block.
///
/// The same escaper both sides share (ADR-6fd69efb629c), applied to a fragment
/// instead of a whole document, with the quotes it wraps a string in taken back
/// off. Escaping by hand here would be a second escaper to keep in step with the
/// one under test.
fn escaped(fragment: &str) -> String {
    let quoted = ank_contract::json::string(fragment);
    quoted[1..quoted.len() - 1].to_string()
}

/// The tool names a `tools/list` reply advertises, in the order it advertises
/// them.
fn advertised(reply: &str) -> Vec<String> {
    reply
        .split("\"name\":\"ank_")
        .skip(1)
        .map(|s| s.split('"').next().unwrap_or("").to_string())
        .collect()
}

/// The id of the task `corpus` seeded, read back out of the binary.
fn seeded_task(repo: &Path) -> String {
    let out = ank(repo, &["find", "--type", "task", "--json"]);
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split("\"id\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .expect("the corpus was seeded with one task")
        .to_string()
}

/// The whole of what the verb has to serve: the handshake, the surface, and one
/// call that reaches the corpus.
///
/// **The three assertions are the criterion, in its order.** `initialize`
/// answers a server. `tools/list` advertises the table, all of it, in its order
/// -- so the count is `COMMANDS.len()` because the list *is* `COMMANDS`, and
/// asserting the equality says that and says which verb went missing when it
/// stops being true. And `tools/call` answers with the document the binary
/// prints for the same verb, compared against a direct run of it rather than
/// against a shape written down here: the fold left the dispatch alone, so the
/// two are the same bytes or the surface has grown a second one.
#[test]
fn the_verb_serves_the_handshake_the_table_and_the_binarys_own_document() {
    let repo = corpus();
    let id = seeded_task(&repo);
    let call = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"ank_show","arguments":{{"arguments":["{id}"]}}}}}}"#
    );
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            &call,
        ],
    );

    // The notification must not have been answered: three requests carried an
    // id, so three replies is the whole of what a correct server sends.
    assert_eq!(
        replies.len(),
        3,
        "a notification was answered, which is a protocol error on our side: {replies:?}"
    );
    assert_eq!(
        field(&replies[0], "protocolVersion").as_deref(),
        Some("2025-06-18")
    );
    assert_eq!(field(&replies[0], "name").as_deref(), Some("ank-mcp"));

    let listed = advertised(&replies[1]);
    let table: Vec<String> = COMMANDS.iter().map(|c| c.name.to_string()).collect();
    assert_eq!(
        listed.len(),
        COMMANDS.len(),
        "the surface advertises {} tools and the table carries {}: a count that \
         disagrees with the table is either a curated subset or a list somebody \
         wrote by hand, and ADR-fd98f4bc6dea allows neither",
        listed.len(),
        COMMANDS.len()
    );
    assert_eq!(
        listed, table,
        "the advertised surface is not the table, in the table's order. \
         ADR-fd98f4bc6dea allows a full-surface passthrough and nothing else, so \
         any difference here is either a curated subset or a list somebody wrote \
         by hand"
    );
    // The verb is a tool of its own surface, and that is the rule working rather
    // than an oversight: a table walked whole cannot skip the row it is being
    // walked for, and skipping it would be the curation the ADR forbids.
    assert!(listed.contains(&"mcp".to_string()), "{:?}", listed);

    // The document, against the binary's own. `ank show --json` run directly in
    // the same corpus, under the same identity, is what a call is: the reply
    // carries those bytes escaped by the one escaper both sides use
    // (ADR-6fd69efb629c), so the comparison is of the document and not of a
    // rendering of it.
    let direct = ank(
        &repo,
        &["show", &id, "--repo", &repo.display().to_string(), "--json"],
    );
    assert!(direct.status.success(), "the direct run must succeed");
    let printed = String::from_utf8_lossy(&direct.stdout).trim().to_string();
    assert!(
        !printed.is_empty(),
        "the direct run printed nothing, so there is no document to compare"
    );
    assert!(
        replies[2].contains(&ank_contract::json::string(&printed)),
        "the call did not answer the document the binary prints. What folded is \
         the file and never the dispatch (ADR-fd98f4bc6dea), so these are the \
         same bytes.\nreply: {}\nbinary: {printed}",
        replies[2]
    );
    assert_eq!(
        field(&replies[2], "isError").as_deref(),
        Some("false"),
        "a call that succeeded is not an error result: {}",
        replies[2]
    );
    assert_eq!(
        field(&replies[2], "exitCode").as_deref(),
        Some("0"),
        "the exit code is on every result, success included: {}",
        replies[2]
    );

    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn a_refused_call_carries_the_code_the_table_declares() {
    let repo = corpus();

    // The expectation comes out of the table, not out of this file: `show`
    // declares that it refuses an unknown id, and with which code.
    let show = ank_contract::spec_of("show").expect("show is a verb");
    let declared = show
        .refuses
        .iter()
        .find(|r| r.code == ExitCode::NotFound)
        .expect("show declares a refusal for an entity that is not there");

    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ank_show","arguments":{"arguments":["TASK-000000000000"]}}}"#,
        ],
    );
    assert_eq!(replies.len(), 1, "{replies:?}");
    let reply = &replies[0];

    assert_eq!(
        field(reply, "exitCode").as_deref(),
        Some(declared.code.code().to_string().as_str()),
        "a refusal must carry the code the table declares for it ({}): {reply}",
        declared.when
    );
    assert_eq!(
        field(reply, "isError").as_deref(),
        Some("true"),
        "a refusal is an error result and not a silent success: {reply}"
    );
    // The refusal is the CLI's own, inherited rather than re-derived: the
    // document the binary wrote on stderr under `--json` is the result's
    // `structuredContent`, whole, hint included (ADR-4d9fb7375dc1).
    let parsed: serde_yaml::Value = serde_yaml::from_str(reply).unwrap();
    let expected: serde_yaml::Value = serde_yaml::from_str(&format!(
        r#"{{"contract":{},"error":{{"code":2,"name":"NotFound","message":"entity not found: TASK-000000000000","next":["ank find TASK-000000000000"],"subject":"TASK-000000000000"}}}}"#,
        ank_contract::CONTRACT_VERSION
    ))
    .unwrap();
    assert_eq!(
        parsed["result"]["structuredContent"], expected,
        "the refusal document must survive the passthrough: {reply}"
    );

    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn the_server_refuses_a_flag_that_would_make_it_two_corpora() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"ank_find","arguments":{"repo":"/somewhere/else"}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ank_find","arguments":{"nonsense":"x"}}}"#,
        ],
    );
    assert!(
        replies[0].contains("belongs to the server"),
        "--repo must be refused by name: the corpus is the server's to choose \
         and never the caller's (ADR-fd98f4bc6dea): {}",
        replies[0]
    );
    assert!(
        replies[1].contains("takes no --nonsense"),
        "a flag the verb does not take is refused by name, against the table: {}",
        replies[1]
    );
    let _ = std::fs::remove_dir_all(&repo);
}

// ---------------------------------------------------------------------------
// Several corpora, and never a merged one (ADR-fd98f4bc6dea, TASK-2f31789f6af2)
// ---------------------------------------------------------------------------
//
// **The clause under test is a distinction, so the test is about what does not
// happen.** Multiplexing is permitted: one server may address several corpora,
// each on its own, the way `--repo` addresses one. Merging is forbidden in the
// same words the superseded decision used -- no merged claim space, no claim
// held on a client's behalf, no arbitration across clones. Two claims taken
// through one server is the permitted half; the forbidden half is only visible
// as an absence, and the place an absence can be read is `refs/ank/claims`,
// which is per repository and is where a merged claim space would have had to
// leave a trace.
//
// **A temporary home, and not the machine's.** What a server may reach is what
// the reader declared, so a test that used the developer's own `corpora.yml`
// would be asserting something about their laptop. The declaration is written
// with `ank config --user`, which is the verb that owns the file (§4,
// ADR-96174f1ac2b7): the surface then finds it by resolving the same home, so a
// disagreement about where that file lives fails here rather than in prose.

/// A reader's home, empty, with no corpus declared in it yet.
fn declaring_home() -> PathBuf {
    scratch::dir("home")
}

/// The repository identity of a corpus, read out of the binary.
///
/// `ank status --json` under `"corpus"` is where ADR-96174f1ac2b7 sends a reader
/// looking for the key, and it is what the surface's own argument documents. So
/// the value this test names a corpus with is the value a client would have
/// obtained, rather than a root commit read out of git here.
fn corpus_identity(repo: &Path, home: &Path) -> String {
    let out = ank_at(repo, Some(home), &["status", "--json"]);
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let id = field(&text, "corpus").expect("status names the corpus it answered about");
    assert_eq!(id.len(), 40, "an identity is a root commit: {id}");
    id
}

/// Every claim ref a corpus holds, by the task each one names.
fn claimed_tasks(repo: &Path) -> Vec<String> {
    let out = Command::new("git")
        .args(["for-each-ref", "--format=%(refname)", "refs/ank/claims"])
        .current_dir(repo)
        .output()
        .expect("git is a hard dependency of this repository");
    assert!(out.status.success(), "git for-each-ref failed");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.rsplit('/').next().map(str::to_string))
        .collect()
}

/// One server, two corpora, two claims, and neither corpus carrying a trace of
/// the other.
///
/// **This is the criterion, and every assertion below is one of its clauses.**
/// A call omitting the argument reaches the corpus the process was addressed
/// with, which is the backwards compatibility clause and is asserted first
/// because every client that exists today makes exactly that call. A call naming
/// a declared identity reaches that corpus and takes a claim there. An identity
/// nobody declared is refused by name, with a §4 code and the command that
/// resolves it, and -- the half that matters -- does not quietly fall back to
/// the corpus the caller did not name. And each corpus ends holding its own
/// claim on its own `refs/ank/claims`, naming its own task and nothing of the
/// other's, which is the ban on a merged claim space made observable.
#[test]
fn two_corpora_through_one_server_land_two_claims_and_no_third() {
    let home = declaring_home();
    let one = corpus_titled("The task of the first corpus", Some(&home));
    let two = corpus_titled("The task of the second corpus", Some(&home));
    let id_two = corpus_identity(&two, &home);
    let task_one = seeded_task(&one);
    let task_two = seeded_task(&two);
    assert_ne!(task_one, task_two, "two corpora mint two ids");

    // Declared with the verb that owns the map. The startup corpus is
    // deliberately *not* declared: it is reachable because it is the startup
    // corpus, and asserting that is asserting the set is "what the reader
    // declared plus that one" rather than "what the reader declared".
    let declare = ank_at(
        &two,
        Some(&home),
        &[
            "config",
            "--user",
            &format!("corpora.{id_two}"),
            &two.display().to_string(),
        ],
    );
    assert!(
        declare.status.success(),
        "the declaration must be written: {}",
        String::from_utf8_lossy(&declare.stderr)
    );

    // A root commit of the right shape that no corpus has and nobody declared.
    let nobodys = "0".repeat(40);

    let replies = talk_at(
        &one,
        Some(&home),
        &[
            &format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"ank_claim","arguments":{{"arguments":["{task_one}"]}}}}}}"#
            ),
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"ank_claim","arguments":{{"arguments":["{task_two}"],"corpus":"{id_two}"}}}}}}"#
            ),
            &format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"ank_find","arguments":{{"corpus":"{nobodys}"}}}}}}"#
            ),
            &format!(
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"ank_find","arguments":{{"corpus":"{id_two}"}}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"ank_find","arguments":{}}}"#,
        ],
    );
    assert_eq!(replies.len(), 5, "{replies:?}");

    // 1. No corpus named: the corpus the process was addressed with, unchanged
    //    from every client that existed before the argument did.
    assert_eq!(
        field(&replies[0], "exitCode").as_deref(),
        Some("0"),
        "a call naming no corpus must reach the startup corpus: {}",
        replies[0]
    );
    assert!(
        replies[0].contains(&task_one),
        "the claim was taken on the startup corpus's own task: {}",
        replies[0]
    );

    // 2. A declared identity: that corpus, addressed on its own.
    assert_eq!(
        field(&replies[1], "exitCode").as_deref(),
        Some("0"),
        "a declared corpus must be reachable by name: {}",
        replies[1]
    );
    assert!(
        replies[1].contains(&task_two),
        "the claim was taken on the named corpus's own task: {}",
        replies[1]
    );

    // 3. An identity nobody declared: refused by name, and nothing runs.
    //    The code is what settles that no fallback happened -- a call that had
    //    quietly gone to the startup corpus would have answered that corpus's
    //    listing with exit 0.
    assert_eq!(
        field(&replies[2], "exitCode").as_deref(),
        Some(ExitCode::Environment.code().to_string().as_str()),
        "an undeclared corpus is refused with the code §4 declares for an \
         environment to repair: {}",
        replies[2]
    );
    assert_eq!(
        field(&replies[2], "isError").as_deref(),
        Some("true"),
        "a refusal is an error result: {}",
        replies[2]
    );
    assert!(
        replies[2].contains(&nobodys),
        "refused by name, so the name is in the refusal: {}",
        replies[2]
    );
    assert!(
        replies[2].contains(&format!("ank config --user corpora.{nobodys}")),
        "every refusal names the command that resolves it (§4): {}",
        replies[2]
    );
    // Nothing ran: what the result carries is a refusal document and no
    // answer, so its only keys are the contract version and the error.
    let refused: serde_yaml::Value = serde_yaml::from_str(&replies[2]).unwrap();
    let keys: Vec<&str> = refused["result"]["structuredContent"]
        .as_mapping()
        .map(|m| m.keys().filter_map(|k| k.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(
        keys,
        ["contract", "error"],
        "the refused call answered a document, so something ran: {}",
        replies[2]
    );

    // 4 and 5. Each corpus answers about itself, and about nothing else. This is
    // the aggregation ADR-621a7fd96ce1 permits: two readings presented one after
    // the other, never one corpus with two sources.
    assert!(
        replies[3].contains("The task of the second corpus")
            && !replies[3].contains("The task of the first corpus"),
        "the named corpus answered about the other one: {}",
        replies[3]
    );
    assert!(
        replies[4].contains("The task of the first corpus")
            && !replies[4].contains("The task of the second corpus"),
        "the startup corpus answered about the other one: {}",
        replies[4]
    );

    // The claim spaces, which are the refs and are per repository. A merged one
    // is what ADR-fd98f4bc6dea forbids in the same words the decision it
    // supersedes used, and this is where it would have had to leave a trace.
    assert_eq!(
        claimed_tasks(&one),
        vec![task_one.clone()],
        "the first corpus must hold its own claim and only its own"
    );
    assert_eq!(
        claimed_tasks(&two),
        vec![task_two.clone()],
        "the second corpus must hold its own claim and only its own"
    );

    let _ = std::fs::remove_dir_all(&one);
    let _ = std::fs::remove_dir_all(&two);
    let _ = std::fs::remove_dir_all(&home);
}

/// The startup corpus is reachable by its own name too, and a path is reachable
/// by no name at all.
///
/// **The set is "what the reader declared plus the startup corpus"**, so the
/// startup corpus has to answer to its identity and not only to the absence of
/// one -- otherwise a client looping over the corpora it can see would be able
/// to name every one of them except the one it is talking to.
///
/// **And a corpus is named by an identity, never by a path.** That is the clause
/// that keeps a declared set from becoming a merged one: a caller who could put
/// a path here would reach every corpus on the machine, which is `--repo` back
/// under another name. The refusal names the command that prints a real one.
#[test]
fn the_startup_corpus_answers_to_its_own_identity_and_a_path_answers_to_nothing() {
    let home = declaring_home();
    let repo = corpus_titled("The only task", Some(&home));
    let id = corpus_identity(&repo, &home);
    let path = repo.display().to_string().replace('\\', "/");

    let replies = talk_at(
        &repo,
        Some(&home),
        &[
            &format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"ank_find","arguments":{{"corpus":"{id}"}}}}}}"#
            ),
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"ank_find","arguments":{{"corpus":"{path}"}}}}}}"#
            ),
        ],
    );
    assert_eq!(replies.len(), 2, "{replies:?}");

    assert_eq!(
        field(&replies[0], "exitCode").as_deref(),
        Some("0"),
        "the corpus the server was addressed with is in the set it may reach, \
         and is reachable by its own identity: {}",
        replies[0]
    );
    assert!(
        replies[0].contains("The only task"),
        "and it answered about itself: {}",
        replies[0]
    );

    assert_eq!(
        field(&replies[1], "isError").as_deref(),
        Some("true"),
        "a path is not a corpus name: {}",
        replies[1]
    );
    assert!(
        replies[1].contains("is not a repository identity")
            && replies[1].contains("ank status --json"),
        "the refusal says what a name is and names the command that prints one: \
         {}",
        replies[1]
    );

    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&home);
}

/// Every tool advertises the argument, asserted through the process.
///
/// The unit test in `crates/ank-mcp` asserts the same property of the generated
/// schema; this asserts it of the bytes that leave the server, which is the rule
/// CLAUDE.md states and this file's own header repeats: what a protocol promises
/// is what leaves the process. A schema that was right in the function and
/// absent from the reply would be exactly the failure the golden harness exists
/// to catch elsewhere.
#[test]
fn every_advertised_tool_carries_the_corpus_argument() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#],
    );
    let listed = advertised(&replies[0]);
    assert_eq!(listed.len(), COMMANDS.len(), "{listed:?}");
    // One tool is one object, and every one of them has to carry the property.
    // Counting is the assertion: a subset would still contain the substring.
    assert_eq!(
        replies[0]
            .matches("\"corpus\":{\"type\":\"string\"")
            .count(),
        COMMANDS.len(),
        "the corpus argument is on every tool or it is a curated subset of the \
         corpora a client can reach per verb (ADR-fd98f4bc6dea): {}",
        replies[0]
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// The version a client is told is the version the binary prints, in both places
/// one leaves this surface (TASK-ae64d1c5678d).
///
/// **Read out of the process, never out of `CARGO_PKG_VERSION`.** A test that
/// compared the constant with itself would pass on the very day the surface went
/// back to reporting the library's number, which is the defect this closes: the
/// crate's version used to reach a client here, and the gate that held it to the
/// release tag went away with the second executable it was written for
/// (ADR-1ea31c2f3c5a). So `ank --version` is run, and what it says is the
/// expectation. CLAUDE.md states the rule this is an instance of.
///
/// **Two places and one number.** `serverInfo` is what a client reads at the
/// handshake; `ank-mcp/<version>` is the typed identity every claim taken
/// through this surface is written under, and it outlives the session in the
/// ref. They are asserted against the same value, because two numbers reaching a
/// reader are two numbers that can drift and only one of them would ever be
/// looked at again.
///
/// The claim is taken through the surface rather than read off a struct: the
/// identity is an environment variable handed to a spawned process, so what
/// proves it is a record the corpus wrote.
#[test]
fn the_surface_reports_the_version_the_binary_prints_and_writes_under_it() {
    let repo = corpus();
    let id = seeded_task(&repo);

    // `ank <version> (<commit>, skill <revision>)` -- the second word, and the
    // only part of that line this is about.
    let printed = ank(&repo, &["--version"]);
    assert!(
        printed.status.success(),
        "ank --version must answer: {}",
        String::from_utf8_lossy(&printed.stderr)
    );
    let line = String::from_utf8_lossy(&printed.stdout).trim().to_string();
    let version = line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();
    assert!(
        !version.is_empty() && version.chars().next().is_some_and(|c| c.is_ascii_digit()),
        "the shape of `ank --version` moved and this test is reading the wrong \
         word of it: {line}"
    );

    let claim = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"ank_claim","arguments":{{"arguments":["{id}"]}}}}}}"#
    );
    let replies = talk_unnamed(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{}}}"#,
            &claim,
        ],
    );
    assert_eq!(replies.len(), 2, "{replies:?}");

    assert_eq!(
        server_info_version(&replies[0]).as_deref(),
        Some(version.as_str()),
        "a client is told a version the binary does not answer with. The number \
         in serverInfo is the executable's, handed down by the dispatch, and the \
         release gates that one against the tag: {}",
        replies[0]
    );

    assert_eq!(
        field(&replies[1], "exitCode").as_deref(),
        Some("0"),
        "the claim must have been taken for its holder to say anything: {}",
        replies[1]
    );
    assert!(
        replies[1].contains(&escaped(&format!(r#""holder":"ank-mcp/{version}""#))),
        "the claim was written under an identity carrying a version the binary \
         does not answer with. It is the same number serverInfo reports, and it \
         is in a ref that outlives this session: {}",
        replies[1]
    );

    let _ = std::fs::remove_dir_all(&repo);
}

/// The escape forms a JSON client actually writes (TASK-1bc1186ad9e7).
///
/// `json.dumps` in Python's standard library escapes every non-ASCII character
/// by default, and RFC 8259 spells a non-BMP code point as a surrogate pair. The
/// first line below is that library's output byte for byte, and this surface
/// answered it `-32700` with `id: null`: a valid request refused, and refused
/// unattributably, so the client could not even tell which of its requests died.
/// The second repeats a key, where RFC 8259 leaves the choice open and every
/// reader in service takes the last value. Both were measured against the binary
/// before the parser moved, and both are what this holds.
///
/// **Driven through the binary, because what is broken is interoperability.** A
/// test that called the parse function would prove the function; what a
/// mainstream client meets is a process reading a line off a pipe, so a process
/// is what is run. The third and fourth lines are controls that already passed
/// before the change -- a BMP escape, and the same character sent as literal
/// UTF-8 -- so a red run says which half moved rather than only that something
/// did. The literal is a fixture asserting a byte sequence, which is the one
/// thing ADR-d3a8dcf38817 exempts.
///
/// **The tool call is the other half of the harm**, and it is the half that
/// reaches the corpus. A refused id costs one reply; a refused argument means no
/// client written this way can put an emoji, a CJK character or an accented name
/// into a title through `ank_new`, a message through `ank_log` or a reason
/// through `ank_close`. So the title is read back out of the corpus with the
/// binary: what is asserted is the code point that arrived, not merely that a
/// line parsed.
#[test]
fn a_request_that_escapes_a_non_bmp_character_is_read_and_not_refused() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc": "2.0", "id": "\ud83d\ude00-alpha", "method": "ping"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"ping","id":3}"#,
            r#"{"jsonrpc": "2.0", "id": "\u00e9-beta", "method": "ping"}"#,
            r#"{"jsonrpc":"2.0","id":"😀-literal","method":"ping"}"#,
            r#"{"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "ank_new", "arguments": {"arguments": ["task"], "title": "\ud83d\ude00 an escaped title", "scope": "src/**", "criteria": "A verifiable criterion."}}}"#,
        ],
    );
    assert_eq!(
        replies.len(),
        5,
        "every one of the five carries an id and is a request: {replies:?}"
    );

    for reply in &replies {
        assert!(
            !reply.contains("-32700"),
            "a valid JSON document was refused as unparseable. The manifest's \
             superset claim is about the grammar and not about the resolver \
             (TASK-1bc1186ad9e7): {reply}"
        );
        assert!(
            !reply.contains("\"id\":null"),
            "a reply carries no id, so a client matching replies to requests \
             cannot attribute this one to anything: {reply}"
        );
    }

    assert_eq!(
        field(&replies[0], "id").as_deref(),
        Some("\u{1f600}-alpha"),
        "the id must come back the string the client sent, decoded from its \
         surrogate pair: {}",
        replies[0]
    );
    assert_eq!(
        field(&replies[1], "id").as_deref(),
        Some("3"),
        "a repeated key is a document a JSON reader resolves, not one it \
         refuses: {}",
        replies[1]
    );
    assert_eq!(
        field(&replies[2], "id").as_deref(),
        Some("\u{e9}-beta"),
        "the BMP control moved, so this is no longer a test of the surrogate \
         pair alone: {}",
        replies[2]
    );
    assert_eq!(
        field(&replies[3], "id").as_deref(),
        Some("\u{1f600}-literal"),
        "the literal control moved, so the escape form is not the difference \
         any more: {}",
        replies[3]
    );
    assert_eq!(
        field(&replies[4], "exitCode").as_deref(),
        Some("0"),
        "the call must have run for its argument to have arrived anywhere: {}",
        replies[4]
    );

    // Out of the corpus and through the binary, because the claim is about the
    // code point and not about the parse: a reader that decoded the pair to
    // anything else would still have answered without a -32700.
    let listed = ank(
        &repo,
        &[
            "find",
            "--type",
            "task",
            "--repo",
            &repo.display().to_string(),
            "--json",
        ],
    );
    assert!(listed.status.success(), "the direct run must succeed");
    let printed = String::from_utf8_lossy(&listed.stdout).to_string();
    assert!(
        printed.contains("\u{1f600} an escaped title"),
        "the escaped argument did not reach the corpus as the character it \
         spells: {printed}"
    );

    let _ = std::fs::remove_dir_all(&repo);
}

/// Every git repository inside a fixture, found rather than listed.
///
/// A directory holding a `HEAD` file and an `objects` directory is one,
/// whether it is the `.git` beside a working tree or a bare corpus. Found,
/// because a list would have to be maintained, and what is being guarded
/// against is exactly a repository nobody remembered to enrol.
fn repositories_under(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if dir.join("HEAD").is_file() && dir.join("objects").is_dir() {
            found.push(dir);
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(e.path());
            }
        }
    }
    found
}

/// What git answers for one key of one repository's own configuration, `None`
/// when the key is unset -- which is the state this asserts against, since an
/// unset `maintenance.auto` means maintenance is on.
///
/// `--local`, so what comes back is the fixture's answer and never the
/// machine's: a contributor carrying `gc.auto` in a global configuration would
/// otherwise read a pass out of a repository that sets nothing.
fn config_of(git_dir: &std::path::Path, key: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("--git-dir")
        .arg(git_dir)
        .args(["config", "--local", "--get", key])
        .output()
        .expect("git must be installed: it is a hard dependency");
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Asserts that every repository under `root` is one git will not maintain.
///
/// Read back out of a freshly built fixture rather than grepped out of this
/// file: what is under test is the configuration `git init` was actually
/// followed by, and a grep passes on a comment and fails on a refactor.
fn assert_unmaintained(root: &std::path::Path) {
    let repos = repositories_under(root);
    assert!(
        !repos.is_empty(),
        "no repository found under {}: this asserts nothing",
        root.display()
    );
    for git_dir in repos {
        let at = git_dir.display();
        assert_eq!(
            config_of(&git_dir, "gc.auto").as_deref(),
            Some("0"),
            "gc.auto at {at}"
        );
        assert_eq!(
            config_of(&git_dir, "maintenance.auto").as_deref(),
            Some("false"),
            "maintenance.auto at {at}"
        );
    }
}

/// A fixture repository is not maintained under the test.
///
/// Measured on 2026-08-30 in run 33284185681: git repacked a fixture between
/// two fingerprints of it -- `objects/maintenance.lock`, a `tmp_pack` and six
/// loose objects in the first, a multi-pack-index, two packs and `info/refs`
/// in the second -- and a test asserting that a read writes nothing failed on
/// one platform of three. Ank had written nothing (TASK-fc6bef21e268).
///
/// The repositories are found by walking the fixture and not named here, so a
/// second one grown under it later is held to this without anyone remembering
/// to enrol it.
#[test]
fn a_fixture_repository_is_not_maintained_under_the_test() {
    let repo = corpus();
    assert_unmaintained(&repo);
    let _ = std::fs::remove_dir_all(&repo);
}

/// The `inputSchema` of every tool, by tool name, out of a `tools/list` reply.
///
/// Parsed, unlike everything [`field`] reads: what is asserted here is that a
/// call satisfies a schema, and a schema is a tree a substring cannot walk.
/// `serde_yaml` reads it, as the rest of this suite reads a `--json` document.
fn published_schemas(reply: &str) -> Vec<(String, serde_yaml::Value)> {
    let doc: serde_yaml::Value =
        serde_yaml::from_str(reply).expect("a tools/list reply is a JSON document");
    doc["result"]["tools"]
        .as_sequence()
        .expect("tools/list answers a list of tools")
        .iter()
        .map(|tool| {
            (
                tool["name"]
                    .as_str()
                    .expect("a tool has a name")
                    .to_string(),
                tool["inputSchema"].clone(),
            )
        })
        .collect()
}

/// Why `value` fails `schema`, or `None` when it satisfies it.
///
/// **The keywords the published schemas use, and a refusal for any other.** A
/// validator that skipped a keyword it did not know would pass a call the
/// schema refuses, which is the defect this suite closes read the other way
/// round; so a keyword this walk does not implement fails the test by name, and
/// whoever adds one to the surface adds it here. The dialect is 2020-12, the one
/// MCP names: `items` beside `prefixItems` governs only the items after them.
fn violation(schema: &serde_yaml::Value, value: &serde_yaml::Value, at: &str) -> Option<String> {
    use serde_yaml::Value;
    let map = schema.as_mapping().expect("a schema is an object");
    for key in map.keys() {
        let key = key.as_str().unwrap_or("");
        let known = [
            "type",
            "properties",
            "required",
            "items",
            "prefixItems",
            "enum",
            "minItems",
            "description",
        ];
        assert!(
            known.contains(&key),
            "the surface publishes `{key}` at {at} and this validator does not \
             implement it, so it would pass a call the schema refuses"
        );
    }
    if let Some(kind) = schema["type"].as_str() {
        let ok = match kind {
            "object" => value.is_mapping(),
            "array" => value.is_sequence(),
            "string" => value.is_string(),
            "boolean" => value.is_bool(),
            other => panic!("type {other} at {at} is not one this validator reads"),
        };
        if !ok {
            return Some(format!("{at}: expected {kind}, got {value:?}"));
        }
    }
    if let Some(allowed) = schema["enum"].as_sequence() {
        if !allowed.contains(value) {
            return Some(format!("{at}: {value:?} is not one of {allowed:?}"));
        }
    }
    if let Some(fields) = value.as_mapping() {
        for name in schema["required"].as_sequence().into_iter().flatten() {
            if !fields.contains_key(name) {
                return Some(format!("{at}: {name:?} is required"));
            }
        }
        if let Some(props) = schema["properties"].as_mapping() {
            for (name, sub) in fields {
                if let Some(prop) = props.get(name) {
                    let at = format!("{at}.{}", name.as_str().unwrap_or("?"));
                    if let Some(why) = violation(prop, sub, &at) {
                        return Some(why);
                    }
                }
            }
        }
    }
    if let Some(items) = value.as_sequence() {
        if let Some(min) = schema["minItems"].as_u64() {
            if (items.len() as u64) < min {
                return Some(format!("{at}: {} items, at least {min}", items.len()));
            }
        }
        let prefix: &[Value] = schema["prefixItems"]
            .as_sequence()
            .map(|s| s.as_slice())
            .unwrap_or(&[]);
        for (i, item) in items.iter().enumerate() {
            let sub = match prefix.get(i) {
                Some(sub) => sub,
                None if schema["items"].is_mapping() => &schema["items"],
                None => continue,
            };
            if let Some(why) = violation(sub, item, &format!("{at}[{i}]")) {
                return Some(why);
            }
        }
    }
    None
}

/// One call per verb that the CLI accepts as written, as the `arguments` of a
/// `tools/call`.
///
/// **Written down, once per verb, and the test refuses a verb without one.**
/// Each is a usage line `ank help <verb>` prints, turned into the object the
/// surface reads: positionals into `arguments`, a flag under its name without
/// its dashes. The list is not the surface -- the surface is the table -- so the
/// first assertion of the test below is that every advertised tool has a call
/// here, and a verb the table gains turns this red until somebody writes one.
const LEGAL_CALLS: &[(&str, &str)] = &[
    ("context", r#"{"arguments":["src/main.rs"]}"#),
    ("claim", r#"{"arguments":["TASK-000000000000"]}"#),
    ("show", r#"{"arguments":["TASK-000000000000"]}"#),
    (
        "log",
        r#"{"arguments":["TASK-000000000000","tried the obvious fix"]}"#,
    ),
    ("verify", r#"{}"#),
    ("done", r#"{}"#),
    ("release", r#"{"reason":"needs a decision"}"#),
    (
        "new",
        r#"{"arguments":["task"],"title":"A task","scope":["src/**"],"criteria":"It holds."}"#,
    ),
    ("find", r#"{"arguments":["query"]}"#),
    ("recall", r#"{"arguments":["why is the index rebuilt"]}"#),
    ("status", r#"{}"#),
    ("review", r#"{}"#),
    (
        "accept",
        r#"{"arguments":["ADR-000000000000","ADR-111111111111"]}"#,
    ),
    ("read", r#"{"arguments":["TASK-000000000000"]}"#),
    (
        "reject",
        r#"{"arguments":["ADR-000000000000"],"reason":"never to bind"}"#,
    ),
    (
        "close",
        r#"{"arguments":["TASK-000000000000"],"reason":"superseded"}"#,
    ),
    (
        "amend",
        r#"{"arguments":["TASK-000000000000"],"blocked-by":["TASK-111111111111"]}"#,
    ),
    (
        "attest",
        r#"{"arguments":["TASK-000000000000"],"proof":"test:1"}"#,
    ),
    ("edit", r#"{"arguments":["TASK-000000000000"]}"#),
    ("graph", r#"{}"#),
    ("scope", r#"{"arguments":["src/main.rs"]}"#),
    ("tui", r#"{}"#),
    ("mcp", r#"{}"#),
    ("watch", r#"{}"#),
    ("check", r#"{"arguments":["src"]}"#),
    ("migrate", r#"{}"#),
    ("archive", r#"{}"#),
    ("config", r#"{"arguments":["default_branch","main"]}"#),
    (
        "signers",
        r#"{"arguments":["add","ssh-ed25519 AAAAC3NzaC1lZDI1NTE5"]}"#,
    ),
    ("init", r#"{}"#),
    ("skills", r#"{}"#),
    ("hooks", r#"{"arguments":["install","claude"]}"#),
    ("update", r#"{}"#),
    ("help", r#"{"arguments":["new","task"]}"#),
];

/// A legal call satisfies the schema the server published for it, for every
/// tool it publishes (GitHub #780, TASK-9885c8401544).
///
/// **Validated against the published document, never against `tools.rs`.** The
/// defect was a schema whose `items` carried the subcommand enum, so that
/// `["install","claude"]` failed on its second item: a client that validates
/// before sending could not call `ank_hooks` or `ank_signers` at all, and the
/// function that wrote the schema was not where that showed. So the schemas
/// come out of the process, and a call is checked against exactly what a client
/// would hold.
///
/// Two further assertions, each a half of the fix the criterion names. The
/// three verbs whose first positional is a fixed word constrain that item and
/// only that one -- a second item outside the enum is accepted, a first one is
/// refused -- and a tool that declares `arguments` required refuses the empty
/// call, so `required` is not decoration.
#[test]
fn a_legal_call_satisfies_the_schema_the_server_publishes_for_it() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#],
    );
    let schemas = published_schemas(&replies[0]);
    assert_eq!(schemas.len(), COMMANDS.len());
    for (tool, schema) in &schemas {
        let verb = tool.strip_prefix("ank_").expect("every tool is ank_<verb>");
        let call = LEGAL_CALLS
            .iter()
            .find(|(v, _)| *v == verb)
            .unwrap_or_else(|| panic!("{tool} is advertised and has no legal call here"))
            .1;
        let call: serde_yaml::Value = serde_yaml::from_str(call).unwrap();
        if let Some(why) = violation(schema, &call, tool) {
            panic!("a legal call to {tool} fails the schema the server published: {why}");
        }
    }

    for verb in ["hooks", "signers", "new"] {
        let tool = format!("ank_{verb}");
        let schema = &schemas.iter().find(|(t, _)| *t == tool).unwrap().1;
        let spec = ank_contract::spec_of(verb).unwrap();
        let first = spec.subcommands[0];
        let later: serde_yaml::Value = serde_yaml::from_str(&format!(
            r#"{{"arguments":["{first}","not-a-subcommand"]}}"#
        ))
        .unwrap();
        assert_eq!(
            violation(schema, &later, &tool),
            None,
            "{tool} holds a later item to the subcommand enum"
        );
        let wrong: serde_yaml::Value =
            serde_yaml::from_str(r#"{"arguments":["not-a-subcommand"]}"#).unwrap();
        assert!(
            violation(schema, &wrong, &tool).is_some(),
            "{tool} no longer constrains its first item to {:?}",
            spec.subcommands
        );
    }

    let empty: serde_yaml::Value = serde_yaml::from_str("{}").unwrap();
    for (tool, schema) in &schemas {
        if schema["required"].as_sequence().is_some() {
            assert!(
                violation(schema, &empty, tool).is_some(),
                "{tool} declares something required and accepts the empty call"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// `ank_graph` takes `--all` (TASK-ef052ab40f0f): the schema the server
/// publishes names it as a switch, and a call carrying it is legal against that
/// schema and is answered.
#[test]
fn the_graph_tool_takes_all() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ank_graph","arguments":{"all":true}}}"#,
        ],
    );
    let schemas = published_schemas(&replies[0]);
    let schema = &schemas
        .iter()
        .find(|(t, _)| t == "ank_graph")
        .expect("ank_graph is published")
        .1;
    assert_eq!(
        schema["properties"]["all"]["type"].as_str(),
        Some("boolean"),
        "ank_graph publishes --all as a switch: {schema:?}"
    );
    let call: serde_yaml::Value = serde_yaml::from_str(r#"{"all":true}"#).unwrap();
    assert_eq!(violation(schema, &call, "ank_graph"), None);
    assert_eq!(
        field(&replies[1], "exitCode").as_deref(),
        Some("0"),
        "the call with all is answered: {}",
        replies[1]
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// `required` is declared exactly where the binary refuses the call without a
/// positional, measured rather than read (GitHub #780).
///
/// **Both directions, through the surface.** A tool that declares `arguments`
/// required is called without them and must come back exit 1, the usage refusal
/// the CLI gives a missing positional -- or 7, which is how `signers` names the
/// key a sub-action acts on, but no such tool is called empty here. A tool that
/// takes a positional and declares none required is called without one and must
/// *not* come back exit 1, or a client is told a call is complete that the
/// binary will refuse as incomplete. Verbs that take no positional are not
/// called: there is nothing to omit, and some of them reach the network or a
/// terminal.
#[test]
fn arguments_are_required_exactly_where_the_binary_refuses_without_them() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#],
    );
    let schemas = published_schemas(&replies[0]);
    let mut requests = Vec::new();
    let mut asked = Vec::new();
    for (i, (tool, schema)) in schemas.iter().enumerate() {
        let required = schema["required"]
            .as_sequence()
            .is_some_and(|r| r.iter().any(|v| v.as_str() == Some("arguments")));
        let takes = schema["properties"]["arguments"].is_mapping();
        // `init` refuses `--repo` whatever it is passed, and the server always
        // passes it, so what it answers empty says nothing about positionals.
        if !takes || tool == "ank_init" {
            continue;
        }
        requests.push(format!(
            r#"{{"jsonrpc":"2.0","id":{i},"method":"tools/call","params":{{"name":"{tool}","arguments":{{}}}}}}"#
        ));
        asked.push((tool.clone(), required));
    }
    let refs: Vec<&str> = requests.iter().map(|s| s.as_str()).collect();
    let answers = talk(&repo, &refs);
    assert_eq!(answers.len(), asked.len(), "{answers:?}");
    for ((tool, required), answer) in asked.iter().zip(&answers) {
        let code = field(answer, "exitCode");
        match required {
            true => assert_eq!(
                code.as_deref(),
                Some("1"),
                "{tool} declares arguments required and the binary takes the \
                 call without them: {answer}"
            ),
            false => assert_ne!(
                code.as_deref(),
                Some("1"),
                "{tool} declares no argument required and the binary refuses \
                 the call without one: {answer}"
            ),
        }
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// What `help --json` declares about each verb that an annotation is derived
/// from: `writes`, `outside`, `destructive` and `open_world`, read out of the
/// binary rather than out of the contract crate.
fn declared_effects(repo: &Path) -> Vec<(String, String, String, bool, bool)> {
    let out = ank(repo, &["help", "--json"]);
    assert!(out.status.success(), "help --json must answer");
    let doc: serde_yaml::Value =
        serde_yaml::from_str(&String::from_utf8_lossy(&out.stdout)).unwrap();
    doc["verbs"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|v| {
            let word = |k: &str| v[k].as_str().unwrap_or("<absent>").to_string();
            let flag = |k: &str| {
                v[k].as_bool()
                    .unwrap_or_else(|| panic!("help --json gives {} no boolean {k}", word("name")))
            };
            (
                word("name"),
                word("writes"),
                word("outside"),
                flag("destructive"),
                flag("open_world"),
            )
        })
        .collect()
}

/// Every tool carries the three hints, each derived from what the table
/// declares and none chosen in the server (GitHub #781, TASK-144743f1d688).
///
/// **All three on every tool, `false` included.** MCP reads an absent
/// `destructiveHint` and an absent `openWorldHint` as `true`, so a tool that
/// left them out would tell a client that `ank_find` may destroy and may reach
/// the internet; the only safe absence is none.
///
/// Two readings, because they fail differently. The hints equal the
/// declarations `help --json` publishes, which is "derived, nothing curated"
/// (ADR-fd98f4bc6dea). And the declarations say what the criterion names --
/// `accept`, `close`, `archive` and `migrate` destroy, `update` alone reaches
/// the open world, and `hooks`, `skills` and `update` are not read-only --
/// because a table that declared nothing anywhere would satisfy the first
/// reading by being uniformly wrong.
#[test]
fn every_tool_carries_annotations_derived_from_the_table() {
    let repo = corpus();
    let declared = declared_effects(&repo);
    let replies = talk(
        &repo,
        &[r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#],
    );
    let doc: serde_yaml::Value = serde_yaml::from_str(&replies[0]).unwrap();
    let tools = doc["result"]["tools"].as_sequence().unwrap();
    assert_eq!(tools.len(), declared.len());
    for (tool, (verb, writes, outside, destructive, open_world)) in tools.iter().zip(&declared) {
        let name = tool["name"].as_str().unwrap();
        assert_eq!(
            name,
            format!("ank_{verb}"),
            "tools/list is the table, in order"
        );
        let hints = &tool["annotations"];
        let hint = |k: &str| {
            hints[k]
                .as_bool()
                .unwrap_or_else(|| panic!("{name} carries no boolean {k}: {hints:?}"))
        };
        let read_only = writes == "nothing" && outside == "nothing";
        assert_eq!(
            hint("readOnlyHint"),
            read_only,
            "{name}: writes {writes}, outside {outside}"
        );
        assert_eq!(
            hint("destructiveHint"),
            *destructive && !read_only,
            "{name}"
        );
        assert_eq!(hint("openWorldHint"), *open_world, "{name}");
    }

    let named = |pick: &dyn Fn(&(String, String, String, bool, bool)) -> bool| {
        declared
            .iter()
            .filter(|d| pick(d))
            .map(|d| d.0.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        named(&|d| d.3),
        ["accept", "reject", "close", "migrate", "archive"],
        "the verbs declaring destructive"
    );
    assert_eq!(
        named(&|d| d.4),
        ["update"],
        "the verbs declaring open_world"
    );
    let read_only = named(&|d| d.1 == "nothing" && d.2 == "nothing");
    for writer in ["hooks", "skills", "update"] {
        assert!(
            !read_only.contains(&writer),
            "{writer} writes outside the corpus and is advertised read-only: {read_only:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// A call whose verb answers `--json` carries that document as
/// `structuredContent` beside the text block (GitHub #781), and a refusal
/// carries the refusal document the binary wrote on stderr (ADR-4d9fb7375dc1).
///
/// The structured half is compared with the text half parsed, so the two are
/// one document and not two renderings that could drift.
#[test]
fn a_call_that_answers_a_document_carries_it_as_structured_content() {
    let repo = corpus();
    let id = seeded_task(&repo);
    let show = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"ank_show","arguments":{{"arguments":["{id}"]}}}}}}"#
    );
    let replies = talk(
        &repo,
        &[
            &show,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ank_show","arguments":{"arguments":["TASK-000000000000"]}}}"#,
        ],
    );
    let found: serde_yaml::Value = serde_yaml::from_str(&replies[0]).unwrap();
    let result = &found["result"];
    let text = result["content"][0]["text"].as_str().unwrap();
    let parsed: serde_yaml::Value = serde_yaml::from_str(text).unwrap();
    assert!(
        result["structuredContent"].is_mapping(),
        "ank_show answers a document and carries no structuredContent: {}",
        replies[0]
    );
    assert_eq!(result["structuredContent"], parsed);
    assert_eq!(
        result["structuredContent"]["id"].as_str(),
        Some(id.as_str())
    );

    let refused: serde_yaml::Value = serde_yaml::from_str(&replies[1]).unwrap();
    assert_eq!(refused["result"]["isError"].as_bool(), Some(true));
    assert_eq!(
        refused["result"]["structuredContent"]["error"]["code"].as_u64(),
        Some(2),
        "a refusal carries its document as structuredContent: {}",
        replies[1]
    );
    let text = refused["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: serde_yaml::Value = serde_yaml::from_str(text).unwrap();
    assert_eq!(refused["result"]["structuredContent"], parsed);
    let _ = std::fs::remove_dir_all(&repo);
}

/// `ank_tui` says it needs a terminal and `ank_mcp` says it is the server
/// itself, in the description a client reads before calling either, and both
/// are what the call then does (GitHub #781).
#[test]
fn the_terminal_and_the_server_say_so_before_they_are_called() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ank_tui","arguments":{}}}"#,
        ],
    );
    let doc: serde_yaml::Value = serde_yaml::from_str(&replies[0]).unwrap();
    let description = |tool: &str| {
        doc["result"]["tools"]
            .as_sequence()
            .unwrap()
            .iter()
            .find(|t| t["name"].as_str() == Some(tool))
            .and_then(|t| t["description"].as_str())
            .unwrap_or_else(|| panic!("{tool} is not listed"))
            .to_string()
    };
    let tui = description("ank_tui");
    assert!(tui.contains("needs a terminal"), "{tui}");
    let mcp = description("ank_mcp");
    assert!(mcp.contains("is the server itself"), "{mcp}");
    // And the description is true of the call: over a pipe the terminal reader
    // refuses on its environment.
    assert_eq!(
        field(&replies[1], "exitCode").as_deref(),
        Some("9"),
        "{}",
        replies[1]
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// **The `skills` tool takes the name** (TASK-b79fa61e90bd): its schema has the
/// one argument the verb table declares, and a call naming a skill answers that
/// skill whole as its document.
#[test]
fn the_skills_tool_takes_a_name_and_answers_that_skill_whole() {
    let repo = corpus();
    let replies = talk(
        &repo,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ank_skills","arguments":{"arguments":["tdd"]}}}"#,
        ],
    );
    let list: serde_yaml::Value = serde_yaml::from_str(&replies[0]).unwrap();
    let tool = list["result"]["tools"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|t| t["name"].as_str() == Some("ank_skills"))
        .expect("ank_skills is published");
    assert_eq!(
        tool["inputSchema"]["properties"]["arguments"]["type"].as_str(),
        Some("array"),
        "the skills tool takes no name: {tool:?}"
    );
    let called: serde_yaml::Value = serde_yaml::from_str(&replies[1]).unwrap();
    let doc = &called["result"]["structuredContent"];
    assert_eq!(doc["name"].as_str(), Some("ank-tdd"), "{}", replies[1]);
    assert!(
        doc["body"]
            .as_str()
            .is_some_and(|b| b.contains("# ank-tdd")),
        "{}",
        replies[1]
    );
    let _ = std::fs::remove_dir_all(&repo);
}

/// A session spoken to in raw bytes, with every reply read as it arrives.
///
/// **Bounded by progress and never by a sleep** (TASK-180d4fba4cc5). A reader
/// thread hands each reply line over a channel, and [`Session::reply`] waits for
/// the next one for a generous while: long enough that a loaded runner never
/// trips it, short enough that a server that stopped answering fails the test
/// instead of hanging the suite. The server is killed when the session is
/// dropped, on a failed assertion too.
struct Session {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    replies: std::sync::mpsc::Receiver<String>,
    /// What marks a process as this session's in the system's table: the path
    /// of the binary it serves from, and whatever the test adds.
    markers: Vec<String>,
}

/// How long a test waits for one reply before calling the server hung. A
/// progress bound: it is never what an assertion measures.
const HUNG: std::time::Duration = std::time::Duration::from_secs(120);

impl Session {
    /// Serves from a link to the binary under `home`, so that every process
    /// the session starts carries a path no other test's does: the server
    /// spawns `current_exe()`, and `watch` takes no `--repo` that would name
    /// the corpus instead. That path is what [`Drop`] hunts for.
    fn start(repo: &Path, home: &Path, envs: &[(&str, &str)], markers: &[String]) -> Session {
        let (key, value) = reader_home(home);
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).expect("the scratch home is writable");
        let exe = bin.join(Path::new(ANK).file_name().expect("the binary has a name"));
        if std::fs::hard_link(ANK, &exe).is_err() {
            std::fs::copy(ANK, &exe).expect("the binary can be copied");
        }
        let tmp = home.join("tmp");
        std::fs::create_dir_all(&tmp).expect("the scratch home is writable");
        let mut cmd = Command::new(&exe);
        cmd.arg("mcp")
            .arg("--repo")
            .arg(repo)
            .env("ANK_AGENT", "test@ank.local")
            .env(key, value)
            // The suite may run under an agent's guards and its watch switch;
            // a replay that goes red only there is measuring the shell.
            .env_remove("ANK_GUARD_EDIT")
            .env_remove("ANK_GUARD_CORPUS")
            .env_remove("ANK_WATCH_DECLARE")
            // An `edit` ended mid-way keeps its scratch file, by design: the
            // text somebody typed is never discarded. Here it lands in the
            // scratch home, which the test removes, and not in the suite's.
            .env("TMPDIR", &tmp)
            .env("TMP", &tmp)
            .env("TEMP", &tmp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("the binary must have been built");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("piped");
        let (tx, replies) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if !line.trim().is_empty() && tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut all = vec![exe.display().to_string()];
        all.extend(markers.iter().cloned());
        Session {
            child,
            stdin,
            replies,
            markers: all,
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        stdin.write_all(bytes).expect("the server reads its input");
        stdin.write_all(b"\n").expect("the server reads its input");
        stdin.flush().expect("the server reads its input");
    }

    fn reply(&mut self, what: &str) -> String {
        self.replies
            .recv_timeout(HUNG)
            .unwrap_or_else(|e| panic!("no reply to {what} ({e}): the session stopped answering"))
    }

    /// Closes the client's side and waits for the server to end on it.
    fn close(mut self) -> std::process::ExitStatus {
        drop(self.stdin.take());
        let deadline = std::time::Instant::now() + HUNG;
        loop {
            if let Some(status) = self.child.try_wait().expect("the server can be waited on") {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the server did not end on end of input"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

impl Drop for Session {
    /// The server, and then every process still carrying a marker: on a failed
    /// assertion this is what keeps a hung `watch` or editor from outliving
    /// the test.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for (pid, _) in processes_carrying(&self.markers) {
            kill_pid(&pid);
        }
    }
}

/// A line that is not UTF-8 is answered `-32700` and the session goes on
/// (GitHub #877).
///
/// Measured before the fix: one byte `0xE9` on a line of its own ended the
/// session at exit 0, and the `ping` written after it was never answered. A
/// line that is JSON but for one such byte is as unattributable as one that is
/// no JSON at all, so it gets the same answer, `id: null`.
#[test]
fn a_line_that_is_not_utf8_is_answered_as_a_parse_error_and_the_session_goes_on() {
    let repo = corpus();
    let home = scratch::dir("mcp-home");
    let mut session = Session::start(&repo, &home, &[], &[]);

    session.send(b"\xe9");
    let bad = session.reply("a lone 0xE9 byte");
    session.send(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\",\"x\":\"caf\xe9\"}");
    let latin = session.reply("a request carrying a Latin-1 byte");
    session.send(br#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#);
    let ping = session.reply("the ping after them");

    for reply in [&bad, &latin] {
        let doc: serde_yaml::Value = serde_yaml::from_str(reply).unwrap();
        assert_eq!(doc["error"]["code"].as_i64(), Some(-32700), "{reply}");
        assert!(doc["id"].is_null(), "{reply}");
    }
    let doc: serde_yaml::Value = serde_yaml::from_str(&ping).unwrap();
    assert_eq!(doc["id"].as_i64(), Some(8), "{ping}");
    assert!(doc["result"].is_mapping(), "{ping}");

    let status = session.close();
    assert!(status.success(), "the server exited {status:?}");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&home);
}

/// Every process whose command line carries one of `markers`, as `(pid, line)`.
///
/// Read from the system's own process table rather than from anything the
/// server reports, since what is asserted is what the server failed to say.
fn processes_carrying(markers: &[String]) -> Vec<(String, String)> {
    let out = match cfg!(windows) {
        true => Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId) $($_.CommandLine)\" }",
            ])
            .output(),
        false => Command::new("ps")
            .args(["-A", "-ww", "-o", "pid=", "-o", "args="])
            .output(),
    }
    .expect("the process table can be listed");
    let me = std::process::id().to_string();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let (pid, args) = l.split_once(' ')?;
            Some((pid.to_string(), args.trim().to_string()))
        })
        .filter(|(pid, args)| {
            *pid != me
                && !args.contains("ProcessId")
                && !args.contains("-o args=")
                && markers.iter().any(|m| args.contains(m.as_str()))
        })
        .collect()
}

fn kill_pid(pid: &str) {
    let _ = match cfg!(windows) {
        true => Command::new("taskkill").args(["/F", "/PID", pid]).output(),
        false => Command::new("kill").args(["-KILL", pid]).output(),
    };
}

/// A call whose child would not end is refused within the bound the session
/// states, leaves no process behind, and the next call is answered (GitHub
/// #877).
///
/// Measured before the fix, under `timeout 6`: `ank_watch` with no argument
/// declared the corpus in `watch.yml` and never answered, and so did `ank_edit`
/// with no field under an `EDITOR` that sleeps; neither session answered the
/// `ping` after it. The bound is shortened to two seconds through
/// `ANK_MCP_CALL_SECONDS` so the test does not wait an hour, and the handshake
/// is read to say so: a client is told the bound before it meets it.
///
/// **Every verb is still advertised**, `watch` and `edit` among them
/// (ADR-fd98f4bc6dea): the repair bounds the call and withholds nothing.
#[test]
fn a_call_that_would_not_end_is_refused_within_the_stated_bound_and_the_session_goes_on() {
    let repo = corpus();
    let id = seeded_task(&repo);
    let home = scratch::dir("mcp-home");
    // The sleep's own number is the marker for the editor's process, which
    // carries nothing else of this test's: the shell holding it is in the
    // table by the same words.
    let sleeper = format!("sleep {}", 7000 + std::process::id() % 2000);
    let editor = format!("{sleeper}; :");
    let mut session = Session::start(
        &repo,
        &home,
        &[("ANK_MCP_CALL_SECONDS", "2"), ("EDITOR", editor.as_str())],
        std::slice::from_ref(&sleeper),
    );

    session.send(br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
    let hello = session.reply("initialize");
    session.send(br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let list = session.reply("tools/list");
    session.send(
        br#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"ank_watch","arguments":{}}}"#,
    );
    let watch = session.reply("ank_watch with no argument");
    session.send(
        format!(
            r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"ank_edit","arguments":{{"arguments":["{id}"]}}}}}}"#
        )
        .as_bytes(),
    );
    let edit = session.reply("ank_edit with no field");
    session.send(br#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#);
    let ping = session.reply("the ping after them");
    // Read while the server still runs, so that its own entry is excluded by
    // pid and every other carrier of a marker is something a call left behind.
    let server = session.child.id().to_string();
    let left: Vec<_> = processes_carrying(&session.markers)
        .into_iter()
        .filter(|(pid, _)| *pid != server)
        .collect();
    let status = session.close();

    let hello: serde_yaml::Value = serde_yaml::from_str(&hello).unwrap();
    let instructions = hello["result"]["instructions"].as_str().unwrap_or("");
    assert!(
        instructions.contains("2 seconds"),
        "the handshake states the bound: {instructions}"
    );
    let expected: Vec<String> = COMMANDS.iter().map(|c| c.name.to_string()).collect();
    assert_eq!(advertised(&list), expected, "every verb stays advertised");

    for (verb, reply, want) in [("watch", &watch, 3), ("edit", &edit, 4)] {
        let doc: serde_yaml::Value = serde_yaml::from_str(reply).unwrap();
        assert_eq!(doc["id"].as_i64(), Some(want), "{reply}");
        let result = &doc["result"];
        assert_eq!(
            result["isError"].as_bool(),
            Some(true),
            "{verb} is refused: {reply}"
        );
        assert_eq!(
            result["exitCode"].as_i64(),
            Some(i64::from(ExitCode::Unavailable.code())),
            "{verb} is refused with the code of a call not to be had: {reply}"
        );
        assert_eq!(
            result["structuredContent"]["error"]["code"].as_i64(),
            Some(i64::from(ExitCode::Unavailable.code())),
            "{reply}"
        );
        let message = result["structuredContent"]["error"]["message"]
            .as_str()
            .unwrap_or("");
        assert!(
            message.contains("2 seconds") && message.contains(verb),
            "the refusal names the verb and the bound: {message}"
        );
    }
    let pong: serde_yaml::Value = serde_yaml::from_str(&ping).unwrap();
    assert_eq!(pong["id"].as_i64(), Some(5));
    assert!(pong["result"].is_mapping(), "{ping}");

    assert!(
        left.is_empty(),
        "a refused call left processes behind: {left:?}"
    );
    assert!(status.success(), "the server exited {status:?}");
    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&home);
}
