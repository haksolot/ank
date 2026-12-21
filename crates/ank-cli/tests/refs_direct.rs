//! A read verb reads `refs/ank/*`, `HEAD` and `origin/HEAD` from git's ref
//! files, and asks git on reftable or any name it does not resolve itself
//! (TASK-b0f279b3de88, ADR-f51124ed593d).
//!
//! The oracle is git itself. A `reftable` directory in the common git
//! directory is a layout ank does not read, so it asks git exactly as it did
//! before this task, while git, whose `files` backend never looks there, goes
//! on answering from the same files. Every clause below runs each verb both
//! ways on one repository, through the binary, and compares what it printed and
//! how it exited, byte for byte, and the git processes `GIT_TRACE` counts at an
//! absolute path.

use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
/// Who reads: holds no claim, so no verb below renews or writes one.
const READER: &str = "claude-code@refs-reader";
/// Who holds the claim the readers see.
const HOLDER: &str = "claude-code@refs-holder";

/// `GIT_TRACE` quotes an argument carrying `%` or `^`, so a call is matched on
/// its unquoted fragments.
const FOR_EACH_REF: [&str; 2] = ["built-in: git for-each-ref ", " refs/ank/"];

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("refs-direct-gitconfig");
        fs::write(
            &p,
            "[commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n[user]\n\tname = t\n\temail = t@example.com\n\
             [gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[core]\n\tautocrlf = false\n\
             [init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        p
    })
    .as_path()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

/// What one invocation printed and how it exited, and the git processes it
/// started, one `GIT_TRACE` line each.
#[derive(Debug)]
struct Run {
    stdout: String,
    stderr: String,
    code: Option<i32>,
    trace: Vec<String>,
}

impl Run {
    fn calls(&self, needle: &str) -> usize {
        self.matching(&[needle])
    }
    fn matching(&self, fragments: &[&str]) -> usize {
        self.trace
            .iter()
            .filter(|l| fragments.iter().all(|f| l.contains(f)))
            .count()
    }
    fn processes(&self) -> usize {
        self.calls("built-in: git ")
    }
    fn answer(&self) -> (&str, &str, Option<i32>) {
        (&self.stdout, &self.stderr, self.code)
    }
}

struct Fixture {
    root: PathBuf,
    repo: PathBuf,
    task: String,
    seq: std::cell::Cell<usize>,
}

impl Fixture {
    /// A repository with a corpus and one task committed, an origin it was
    /// pushed to whose `HEAD` names `main`, and the task claimed by
    /// [`HOLDER`], so `refs/ank/claims/` holds one loose ref.
    fn new(what: &str) -> Fixture {
        let root = scratch::dir(&format!("refs-direct-{what}"));
        let repo = root.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let mut f = Fixture {
            root,
            repo,
            task: String::new(),
            seq: std::cell::Cell::new(0),
        };
        let origin = f.root.join("origin.git");
        f.git_in(&f.root.clone(), &["init", "-q", "--bare", "origin.git"]);
        f.git(&["init", "-q", "-b", "main"]);
        f.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        f.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
        f.git(&["push", "-q", "origin", "main"]);
        f.git(&["fetch", "-q", "origin"]);
        f.git(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ]);
        f.ok(&["init"], HOLDER);
        let out = f.ank(
            &[
                "new",
                "task",
                "--title",
                "a task read from the ref files",
                "--scope",
                "src/a.rs",
                "--criteria",
                "the refs are read",
                "--no-verify",
            ],
            HOLDER,
        );
        assert!(out.status.success(), "new: {}", text(&out.stderr));
        f.task = text(&out.stdout)
            .split_whitespace()
            .nth(1)
            .expect("new prints the id")
            .to_string();
        fs::create_dir_all(f.repo.join("src")).unwrap();
        fs::write(f.repo.join("src/a.rs"), "fn a() {}\n").unwrap();
        f.git(&["add", "-A"]);
        f.git(&["commit", "-q", "-m", "corpus"]);
        f.git(&["push", "-q", "origin", "main"]);
        let task = f.task.clone();
        f.ok(&["claim", &task], HOLDER);
        f.git(&["add", "-A"]);
        f.git(&["commit", "-q", "-m", "claim"]);
        f
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let config = isolated_git_config();
        let tmp = scratch::root();
        let mut c = Command::new(program);
        c.env("GIT_CONFIG_GLOBAL", config)
            .env("GIT_CONFIG_SYSTEM", config)
            .env("TMPDIR", tmp)
            .env("TMP", tmp)
            .env("TEMP", tmp)
            .env_remove("GIT_TRACE")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_CEILING_DIRECTORIES")
            .env_remove("EDITOR")
            .env_remove("VISUAL")
            .current_dir(dir);
        c
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.command("git", dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
        text(&out.stdout).trim().to_string()
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.repo.clone(), args)
    }

    fn ank_in(&self, dir: &Path, args: &[&str], agent: &str, trace: Option<&Path>) -> Output {
        let mut c = self.command(ANK, dir);
        c.args(args).env("ANK_AGENT", agent);
        if let Some(t) = trace {
            c.env("GIT_TRACE", t);
        }
        c.output().expect("the binary must have been built")
    }

    fn ank(&self, args: &[&str], agent: &str) -> Output {
        self.ank_in(&self.repo.clone(), args, agent, None)
    }

    fn ok(&self, args: &[&str], agent: &str) {
        let out = self.ank(args, agent);
        assert!(
            out.status.success(),
            "ank {args:?}: {}{}",
            text(&out.stdout),
            text(&out.stderr)
        );
    }

    /// One traced invocation by [`READER`] in `dir`.
    fn run_in(&self, dir: &Path, args: &[&str]) -> Run {
        let n = self.seq.get();
        self.seq.set(n + 1);
        let trace = self.root.join(format!("trace-{n}"));
        let out = self.ank_in(dir, args, READER, Some(&trace));
        let trace = fs::read_to_string(&trace)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect();
        Run {
            stdout: text(&out.stdout),
            stderr: text(&out.stderr),
            code: out.status.code(),
            trace,
        }
    }

    /// A warm run: one untraced-for-the-answer run first, so the cache and the
    /// index are what a second invocation finds.
    fn warm_in(&self, dir: &Path, args: &[&str]) -> Run {
        self.run_in(dir, args);
        self.run_in(dir, args)
    }

    fn common(&self) -> PathBuf {
        self.repo.join(".git")
    }

    /// `args` run warm in `dir` as ank reads the refs, then as git answers
    /// them: the two answers, in that order.
    fn both_in(&self, dir: &Path, args: &[&str]) -> (Run, Run) {
        let direct = self.warm_in(dir, args);
        let switch = self.common().join("reftable");
        fs::create_dir(&switch).unwrap();
        let asked = self.warm_in(dir, args);
        fs::remove_dir(&switch).unwrap();
        (direct, asked)
    }

    /// Every verb the criterion names prints the same bytes and exits the same
    /// both ways in `dir`, and never starts more git processes reading the files.
    fn same_in(&self, dir: &Path, shape: &str) {
        let task = self.task.clone();
        let verbs: [&[&str]; 6] = [
            &["show", &task],
            &["status"],
            &["status", "--json"],
            &["context"],
            &["find", "read"],
            &["find", "read", "--json"],
        ];
        for args in verbs {
            let (direct, asked) = self.both_in(dir, args);
            assert_eq!(
                direct.answer(),
                asked.answer(),
                "{shape}: ank {args:?} answers differently from the ref files than from git"
            );
            assert!(
                direct.processes() <= asked.processes(),
                "{shape}: ank {args:?} started more git reading the files ({}) than asking git ({}):\n{:#?}",
                direct.processes(),
                asked.processes(),
                direct.trace
            );
        }
    }

    fn same(&self, shape: &str) {
        self.same_in(&self.repo.clone(), shape);
    }

    fn loose_claim(&self) -> PathBuf {
        self.common().join("refs/ank/claims").join(&self.task)
    }

    fn packed(&self) -> String {
        fs::read_to_string(self.common().join("packed-refs")).unwrap_or_default()
    }
}

/// The counts the criterion names, against git answering as before: one fewer
/// on show <id>, four on status, two on context and find <word>.
#[test]
fn a_warm_read_verb_starts_the_fewer_git_processes_the_criterion_names() {
    let f = Fixture::new("counts");
    // An ADR ratified by a `ratify <id>` commit, as this repository's oldest
    // are, so the verbs that walk for such anchors resolve HEAD as they do
    // here.
    let out = f.ank(
        &[
            "new",
            "adr",
            "--title",
            "refs are read from the files",
            "--scope",
            "src/a.rs",
            "--constraint",
            "the refs are read from the files",
        ],
        HOLDER,
    );
    assert!(out.status.success(), "new adr: {}", text(&out.stderr));
    let adr = text(&out.stdout)
        .split_whitespace()
        .nth(1)
        .expect("new prints the id")
        .to_string();
    f.git(&["add", "-A"]);
    f.git(&["commit", "-q", "-m", "adr"]);
    f.ok(&["accept", &adr], HOLDER);
    crate::legacy_anchor::commit(&|args| f.git(args), &adr, false);
    let task = f.task.clone();
    for (args, fewer) in [
        (vec!["show", task.as_str()], 1),
        (vec!["status"], 4),
        (vec!["context"], 2),
        (vec!["find", "read"], 2),
    ] {
        let (direct, asked) = f.both_in(&f.repo.clone(), &args);
        assert_eq!(direct.answer(), asked.answer(), "ank {args:?}");
        assert_eq!(
            asked.processes() - direct.processes(),
            fewer,
            "ank {args:?}: {} git processes asking git, {} reading the files\nasked: {:#?}\ndirect: {:#?}",
            asked.processes(),
            direct.processes(),
            asked.trace,
            direct.trace
        );
        assert_eq!(
            direct.matching(&FOR_EACH_REF),
            0,
            "ank {args:?} still lists refs/ank/ through git"
        );
    }
}

#[test]
fn every_ank_ref_loose_reads_as_git_reads_it() {
    let f = Fixture::new("loose");
    assert!(f.loose_claim().is_file());
    assert!(!f.packed().contains("refs/ank/"));
    f.same("all loose");
}

#[test]
fn every_ank_ref_packed_reads_as_git_reads_it() {
    let f = Fixture::new("packed");
    f.git(&["pack-refs", "--all"]);
    assert!(!f.loose_claim().exists(), "pack-refs left the claim loose");
    assert!(f.packed().contains(&format!("refs/ank/claims/{}", f.task)));
    f.same("all packed");
}

/// A ref both packed and loose is the loose one. The packed copy is the same
/// claim with its lease already expired, so a verb reading it would print the
/// claim lapsed, where the loose one, written after, holds it live.
#[test]
fn a_loose_ref_newer_than_its_packed_copy_wins_as_in_git() {
    let f = Fixture::new("both");
    let name = format!("refs/ank/claims/{}", f.task);
    let live = f.git(&["rev-parse", &name]);
    let record = f.git(&["cat-file", "-p", &live]);
    let claimed = record
        .lines()
        .find_map(|l| l.strip_prefix("claimed: "))
        .expect("a claim record carries claimed:");
    let lapsed: String = record
        .lines()
        .map(|l| match l.strip_prefix("expires: ") {
            Some(_) => format!("expires: {claimed}\n"),
            None => format!("{l}\n"),
        })
        .collect();
    assert_ne!(lapsed, format!("{record}\n"));
    let path = f.root.join("lapsed-record");
    fs::write(&path, &lapsed).unwrap();
    let older = f.git(&["hash-object", "-w", path.to_str().unwrap()]);
    f.git(&["update-ref", &name, &older]);
    f.git(&["pack-refs", "--all"]);
    f.git(&["update-ref", &name, &live]);
    assert_eq!(fs::read_to_string(f.loose_claim()).unwrap().trim(), live);
    assert!(f.packed().contains(&format!("{older} {name}")));
    f.same("packed and loose, the loose newer");
    let show = f.warm_in(&f.repo.clone(), &["status", "--json"]);
    assert!(
        !show.stdout.contains("lapsed"),
        "the packed copy was read over the loose one:\n{}",
        show.stdout
    );
}

#[test]
fn an_unborn_head_reads_as_git_reads_it() {
    let f = Fixture::new("unborn");
    f.git(&["symbolic-ref", "HEAD", "refs/heads/unborn"]);
    f.same("unborn HEAD");
}

#[test]
fn a_detached_head_reads_as_git_reads_it() {
    let f = Fixture::new("detached");
    f.git(&["checkout", "-q", "--detach"]);
    f.same("detached HEAD");
}

#[test]
fn an_absent_origin_head_reads_as_git_reads_it() {
    let f = Fixture::new("no-origin-head");
    f.git(&["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"]);
    f.same("origin/HEAD absent");
}

/// A linked worktree keeps its HEAD in its own git directory and every other
/// ref in the common one.
#[test]
fn a_worktree_reads_as_git_reads_it() {
    let f = Fixture::new("worktree");
    let wt = f.root.join("wt");
    f.git(&["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]);
    f.same_in(&wt, "a worktree");
    let (direct, _) = f.both_in(&wt, &["status"]);
    assert_eq!(direct.calls("symbolic-ref"), 0, "{:#?}", direct.trace);
}

/// `extensions.refStorage`, whatever it names, is a layout ank does not read:
/// git is asked, as before. On a git too old to know the extension, git
/// refuses the repository, and that refusal is what ank reports, as before.
#[test]
fn a_repository_declaring_ref_storage_is_answered_by_git() {
    let f = Fixture::new("refstorage");
    let task = f.task.clone();
    let direct = f.warm_in(&f.repo.clone(), &["show", &task]);
    assert_eq!(direct.matching(&FOR_EACH_REF), 0, "{:#?}", direct.trace);
    f.git(&["config", "core.repositoryformatversion", "1"]);
    f.git(&["config", "extensions.refStorage", "files"]);
    let git_knows = f
        .command("git", &f.repo)
        .args(["for-each-ref", "refs/ank/"])
        .output()
        .unwrap()
        .status
        .success();
    let run = f.warm_in(&f.repo.clone(), &["show", &task]);
    if git_knows {
        assert_eq!(run.answer(), direct.answer());
        assert_eq!(run.matching(&FOR_EACH_REF), 1, "{:#?}", run.trace);
    } else {
        // git refuses the repository before ank reaches the plane; what is
        // measured is that ank read no ref file in git's stead.
        assert_ne!(run.answer(), direct.answer());
    }
}

/// A reftable repository has no ref files to read; git answers every read.
#[test]
fn a_reftable_repository_is_answered_by_git() {
    let root = scratch::dir("refs-direct-reftable");
    let f = Fixture {
        root: root.clone(),
        repo: root.join("repo"),
        task: String::new(),
        seq: std::cell::Cell::new(0),
    };
    let init = f
        .command("git", &root)
        .args(["init", "-q", "-b", "main", "--ref-format=reftable", "repo"])
        .output()
        .unwrap();
    if !init.status.success() {
        eprintln!(
            "skipped: this git cannot create a reftable repository: {}",
            text(&init.stderr)
        );
        return;
    }
    f.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
    f.ok(&["init"], HOLDER);
    let out = f.ank(
        &[
            "new",
            "task",
            "--title",
            "reftable",
            "--scope",
            "src/a.rs",
            "--criteria",
            "c",
            "--no-verify",
        ],
        HOLDER,
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let task = text(&out.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_string();
    f.git(&["add", "-A"]);
    f.git(&["commit", "-q", "-m", "corpus"]);
    f.ok(&["claim", &task], HOLDER);
    let show = f.warm_in(&f.repo.clone(), &["show", &task]);
    assert_eq!(show.code, Some(0), "{}", show.stderr);
    assert!(show.stdout.contains(HOLDER) || show.stdout.contains(&task));
    assert_eq!(show.matching(&FOR_EACH_REF), 1, "{:#?}", show.trace);
    let status = f.warm_in(&f.repo.clone(), &["status"]);
    assert_eq!(
        status.calls("built-in: git symbolic-ref --quiet HEAD"),
        1,
        "{:#?}",
        status.trace
    );
}

/// A default branch carrying `^`, `~` or `:` is a revision expression and not
/// a name: git resolves it, as before.
#[test]
fn a_default_branch_carrying_rev_syntax_is_resolved_by_git() {
    for name in ["main~0", "main^0", "main:"] {
        let f = Fixture::new(&format!("revsyntax-{}", name.len()));
        f.ok(&["config", "default_branch", name], HOLDER);
        f.git(&["add", "-A"]);
        f.git(&["commit", "-q", "-m", "default branch"]);
        let (direct, asked) = f.both_in(&f.repo.clone(), &["status"]);
        assert_eq!(direct.answer(), asked.answer(), "default_branch {name}");
        let rev = format!("{name}^{{commit}}");
        let call = ["built-in: git rev-parse --verify --quiet ", rev.as_str()];
        assert_eq!(
            direct.matching(&call),
            1,
            "default_branch {name}: {:#?}",
            direct.trace
        );
    }
}

/// A tag named like the default branch may win git's name resolution: git is
/// asked, and what it answers is what ank prints.
#[test]
fn a_tag_named_like_the_default_branch_is_resolved_by_git() {
    let f = Fixture::new("tag");
    f.git(&["tag", "main", "HEAD~1"]);
    let (direct, asked) = f.both_in(&f.repo.clone(), &["status"]);
    assert_eq!(direct.answer(), asked.answer());
    assert_eq!(
        direct.matching(&["built-in: git rev-parse --verify --quiet ", "main^{commit}"]),
        1,
        "{:#?}",
        direct.trace
    );
}
