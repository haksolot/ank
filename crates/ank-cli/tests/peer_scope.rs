//! A local glob never covers a peer-qualified path (issue #502,
//! TASK-c666eb306102).
//!
//! `bb:src/x.rs` names a file under the root of the peer `bb`, and §7 makes the
//! `<peer>:<glob>` form the only thing that crosses. The perimeter used to be
//! matched as one string against every glob, so a bare `**` bound every peer,
//! declared or not, and declaring a peer silently widened every entity scoped
//! `**` in the corpus.
//!
//! **Through the binary, over two corpora**: `a` declares `bb` as `../b`, and
//! carries one entity per side of the boundary. `b` exists so the declaration
//! resolves to a readable corpus, which is the shape the issue was reported in.

use crate::scratch;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@peer-scope";

/// Scoped `**`: every path here, and nothing in a peer.
const STAR: &str = "ADR-aaaaaaaaaaaa";
/// Scoped `src/**`, the local glob that happened not to match `bb:src/x.rs`
/// only because of the prefix.
const SRC: &str = "ADR-bbbbbbbbbbbb";
/// Scoped `bb:**`: every path in the peer `bb`, and nothing here.
const PEER: &str = "ADR-cccccccccccc";

fn ank(dir: &Path, args: &[&str]) -> Output {
    let root = scratch::root();
    Command::new(ANK)
        .args(args)
        .current_dir(dir)
        .env("ANK_AGENT", AGENT)
        .env("TMPDIR", root)
        .env("TMP", root)
        .env("TEMP", root)
        .env("NO_COLOR", "1")
        .output()
        .expect("the binary runs")
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = ank(dir, args);
    assert!(
        out.status.success(),
        "ank {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn git_init(dir: &Path) {
    let out = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(dir)
        .output()
        .expect("git must be on PATH");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn corpus(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git_init(dir);
    ok(dir, &["init"]);
}

/// An accepted ADR, written by hand: `accept` signs and commits, which is a
/// different verb's test. What matters here is a binding rule and its scope.
fn adr(repo: &Path, id: &str, glob: &str) {
    fs::write(
        repo.join(format!(".ank/entities/{id}.md")),
        format!(
            "---\nid: {id}\ntype: adr\nslug: s-{id}\ntitle: Scoped {glob}\n\
             created: 2026-08-01T00:00:00Z\nstatus: accepted\nscope:\n  - '{glob}'\n\
             constraint: |\n  A rule.\nschema: 1\nversion: 1\n---\n\nWhy.\n"
        ),
    )
    .unwrap();
}

#[test]
fn a_local_glob_never_covers_a_peer_path() {
    let base = scratch::dir("peer-scope");
    let a = base.join("a");
    let b = base.join("b");
    corpus(&b);
    corpus(&a);
    ok(&a, &["config", "peers.bb", "../b"]);
    adr(&a, STAR, "**");
    adr(&a, SRC, "src/**");
    adr(&a, PEER, "bb:**");

    let listed = |args: &[&str]| -> Vec<&'static str> {
        let text = ok(&a, args);
        [STAR, SRC, PEER]
            .into_iter()
            .filter(|id| text.contains(&id[..8]))
            .collect()
    };

    // A declared peer, on a path that exists nowhere: only the entry that
    // spells the peer.
    assert_eq!(listed(&["scope", "bb:does/not/exist.txt"]), [PEER]);
    assert_eq!(listed(&["scope", "bb:src/x.rs"]), [PEER]);
    assert_eq!(listed(&["context", "bb:src/x.rs"]), [PEER]);
    // A name no declaration spells: nothing at all, `**` included.
    assert_eq!(listed(&["scope", "zz:whatever"]), Vec::<&str>::new());
    assert_eq!(listed(&["context", "zz:whatever"]), Vec::<&str>::new());
    // The local side is unchanged: `**` and `src/**` bind here, `bb:**` does not.
    assert_eq!(listed(&["scope", "src/x.rs"]), [STAR, SRC]);
    assert_eq!(listed(&["context", "src/x.rs"]), [STAR, SRC]);

    let _ = fs::remove_dir_all(&base);
}

// ---------------------------------------------------------------------------
// A brace group's empty alternative and a bracket group (ADR-1887d0e68e51,
// TASK-024d011e5c73, issues #862 and #874).
//
// `go.mod{,.jinja}` covered `go.mod.jinja` and not `go.mod`, and
// `app/[id]/page.tsx` covered nothing, while `new` printed created and `check`
// reported the first silent and the second dead. Through the binary, over a
// repository tracking the four files the criterion names.
// ---------------------------------------------------------------------------

/// The files the criterion names, tracked and committed in `dir`.
fn track_the_glob_files(dir: &Path) {
    fs::create_dir_all(dir.join("app/[id]")).unwrap();
    fs::create_dir_all(dir.join("src")).unwrap();
    for f in ["go.mod", "go.mod.jinja", "app/[id]/page.tsx", "src/a.rs"] {
        fs::write(dir.join(f), "x\n").unwrap();
    }
    git_commit(dir, "the four files");
}

fn git_commit(dir: &Path, message: &str) {
    for args in [
        &["add", "-A"][..],
        &[
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            message,
        ][..],
    ] {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git must be on PATH");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

const EMPTY_FIRST: &str = "ADR-111111111111";
const EMPTY_LAST: &str = "ADR-222222222222";
const BRACKET_FILE: &str = "ADR-333333333333";
const BRACKET_TREE: &str = "ADR-444444444444";
const BRACKET_CLASS: &str = "ADR-555555555555";

/// Which of `ids` the output of `ank <args>` names.
fn listed_of(dir: &Path, args: &[&str], ids: &[&'static str]) -> Vec<&'static str> {
    let text = ok(dir, args);
    ids.iter()
        .copied()
        .filter(|id| text.contains(&id[..8]))
        .collect()
}

#[test]
fn an_empty_alternative_covers_the_bare_name_and_a_bracket_group_covers_itself() {
    let base = scratch::dir("scope-globs");
    let a = base.join("a");
    corpus(&a);
    track_the_glob_files(&a);
    adr(&a, EMPTY_FIRST, "go.mod{,.jinja}");
    adr(&a, EMPTY_LAST, "go.mod{.jinja,}");
    adr(&a, BRACKET_FILE, "app/[id]/page.tsx");
    adr(&a, BRACKET_TREE, "app/[id]/**");
    adr(&a, BRACKET_CLASS, "src/[ab].rs");
    git_commit(&a, "five adr");
    let all = [
        EMPTY_FIRST,
        EMPTY_LAST,
        BRACKET_FILE,
        BRACKET_TREE,
        BRACKET_CLASS,
    ];

    assert_eq!(
        listed_of(&a, &["scope", "go.mod"], &all),
        [EMPTY_FIRST, EMPTY_LAST],
        "the empty alternative is the bare name"
    );
    assert_eq!(
        listed_of(&a, &["scope", "go.mod.jinja"], &all),
        [EMPTY_FIRST, EMPTY_LAST]
    );
    assert_eq!(
        listed_of(&a, &["scope", "app/[id]/page.tsx"], &all),
        [BRACKET_FILE, BRACKET_TREE],
        "a bracket group also covers the path it spells"
    );
    assert_eq!(
        listed_of(&a, &["scope", "src/a.rs"], &all),
        [BRACKET_CLASS],
        "a bracket group is still a class"
    );

    let check = ank(&a, &["check"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(!text.contains("dead scope"), "{text}");
    for glob in [
        "go.mod{,.jinja}",
        "go.mod{.jinja,}",
        "app/[id]/page.tsx",
        "app/[id]/**",
        "src/[ab].rs",
    ] {
        assert!(
            !text.contains(&format!("dead scope '{glob}'")),
            "{glob} is reported dead:\n{text}"
        );
    }

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_peer_qualified_scope_reads_braces_and_brackets_the_same_way() {
    let base = scratch::dir("scope-globs-peer");
    let a = base.join("a");
    let b = base.join("b");
    corpus(&b);
    track_the_glob_files(&b);
    corpus(&a);
    ok(&a, &["config", "peers.bb", "../b"]);
    adr(&a, EMPTY_FIRST, "bb:go.mod{,.jinja}");
    adr(&a, EMPTY_LAST, "bb:go.mod{.jinja,}");
    adr(&a, BRACKET_FILE, "bb:app/[id]/page.tsx");
    adr(&a, BRACKET_TREE, "bb:app/[id]/**");
    adr(&a, BRACKET_CLASS, "bb:src/[ab].rs");
    let all = [
        EMPTY_FIRST,
        EMPTY_LAST,
        BRACKET_FILE,
        BRACKET_TREE,
        BRACKET_CLASS,
    ];

    assert_eq!(
        listed_of(&a, &["scope", "bb:go.mod"], &all),
        [EMPTY_FIRST, EMPTY_LAST]
    );
    assert_eq!(
        listed_of(&a, &["scope", "bb:go.mod.jinja"], &all),
        [EMPTY_FIRST, EMPTY_LAST]
    );
    assert_eq!(
        listed_of(&a, &["scope", "bb:app/[id]/page.tsx"], &all),
        [BRACKET_FILE, BRACKET_TREE]
    );
    assert_eq!(
        listed_of(&a, &["scope", "bb:src/a.rs"], &all),
        [BRACKET_CLASS]
    );

    let check = ank(&a, &["check", "--peers"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    for glob in [
        "go.mod{,.jinja}",
        "go.mod{.jinja,}",
        "app/[id]/page.tsx",
        "app/[id]/**",
        "src/[ab].rs",
    ] {
        assert!(
            !text.contains(&format!("dead scope 'bb:{glob}'")),
            "bb:{glob} is reported dead:\n{text}"
        );
    }

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_verifier_reading_a_bracket_directory_gets_a_new_key_when_a_file_in_it_changes() {
    let base = scratch::dir("scope-globs-verifier");
    let a = base.join("a");
    corpus(&a);
    ok(&a, &["config", "default_branch", "main"]);
    ok(
        &a,
        &["config", "verifiers.app.run", "echo app >> ../app.count"],
    );
    ok(
        &a,
        &["config", "verifiers.app.inputs", r#"["app/[id]/**"]"#],
    );
    track_the_glob_files(&a);

    let runs = || -> usize {
        fs::read_dir(a.join(".git/ank/runs"))
            .map(|d| d.count())
            .unwrap_or(0)
    };
    let count = || -> usize {
        fs::read_to_string(base.join("app.count"))
            .map(|t| t.lines().count())
            .unwrap_or(0)
    };

    fs::write(a.join("app/[id]/page.tsx"), "one\n").unwrap();
    ok(&a, &["verify"]);
    assert_eq!((count(), runs()), (1, 1), "the change is under app/[id]/**");

    fs::write(a.join("app/[id]/page.tsx"), "two\n").unwrap();
    ok(&a, &["verify"]);
    assert_eq!(
        (count(), runs()),
        (2, 2),
        "a new content of app/[id]/page.tsx is a new key"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn a_scope_typed_with_backslashes_is_stored_with_slashes_as_today() {
    let base = scratch::dir("scope-globs-backslash");
    let a = base.join("a");
    corpus(&a);
    track_the_glob_files(&a);
    let out = ok(
        &a,
        &[
            "new",
            "task",
            "--title",
            "backslashes",
            "--scope",
            r"app\[id]\**",
            "--scope",
            r"src\[ab].rs",
            "--criteria",
            "c",
            "--no-verify",
        ],
    );
    let id = out
        .split_whitespace()
        .find(|w| w.starts_with("TASK-"))
        .expect("new prints the id");
    let text = fs::read_to_string(a.join(format!(".ank/entities/{id}.md"))).unwrap();
    assert!(
        text.contains("scope:\n  - app/[id]/**\n  - src/[ab].rs\nblocked_by:"),
        "{text}"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn help_scope_lists_the_glob_forms_a_scope_accepts() {
    let base = scratch::dir("scope-globs-help");
    let help = ok(&base, &["help", "scope"]);
    for form in [
        "**",
        "{a,b}",
        "go.mod{,.jinja}",
        "[ab]",
        "app/[id]/**",
        "backslash",
    ] {
        assert!(help.contains(form), "ank help scope omits {form}:\n{help}");
    }
    let _ = fs::remove_dir_all(&base);
}
