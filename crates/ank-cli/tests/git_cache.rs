//! The git version and the repository's directories come from a cache kept
//! across invocations (TASK-032a158c2010, ADR-f51124ed593d).
//!
//! Every read verb asked `git version` and `git rev-parse --path-format=absolute
//! --git-dir --git-common-dir --show-toplevel` on every invocation: two
//! processes whose answers only change when the git binary or the repository's
//! layout does. They are kept in `<git dir>/ank/git-cache`, keyed on what
//! changes them, and every clause below is observed through the binary: the
//! bytes and the exit it prints, and the git processes `GIT_TRACE` counts at an
//! absolute path.

use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const AGENT: &str = "claude-code@git-cache";
const EXE: &str = std::env::consts::EXE_SUFFIX;

/// The variables under which the cache is neither read nor written.
const OFF: [&str; 4] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_CEILING_DIRECTORIES",
];

const VERSION_CALL: &str = "built-in: git version";
const DIRS_CALL: &str =
    "built-in: git rev-parse --path-format=absolute --git-dir --git-common-dir --show-toplevel";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("git-cache-gitconfig");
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

/// The git `Command::new("git")` reaches with the suite's own PATH.
fn real_git() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let path = std::env::var_os("PATH").expect("the suite runs with a PATH");
        std::env::split_paths(&path)
            .map(|d| d.join(format!("git{EXE}")))
            .find(|p| p.is_file())
            .expect("git must be on PATH")
    })
    .as_path()
}

/// A `git` that runs the real one as its child, built twice with two sizes:
/// what replacing the binary on PATH means, without depending on a shell. With
/// `STUB_GIT_VERSION` set it answers `--version` itself.
const STUB: &str = r#"
fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        if let Some(v) = std::env::var_os("STUB_GIT_VERSION") {
            println!("git version {}", v.to_string_lossy());
            return;
        }
    }
    let real = std::env::var_os("STUB_REAL_GIT").expect("STUB_REAL_GIT");
    let status = std::process::Command::new(real).args(args).status().expect("real git");
    std::process::exit(status.code().unwrap_or(1));
}
"#;

fn stub(variant: usize) -> &'static Path {
    static PATHS: [OnceLock<PathBuf>; 2] = [OnceLock::new(), OnceLock::new()];
    PATHS[variant]
        .get_or_init(|| {
            let src = scratch::path(&format!("git-cache-stub-{variant}.rs"));
            let exe = scratch::path(&format!("git-cache-stub-{variant}{EXE}"));
            // The second variant carries a padding the first does not, so the
            // two binaries differ in size.
            let pad = if variant == 0 {
                String::new()
            } else {
                format!(
                    "\n#[used] static PAD: [u8; 65536] = [7; 65536];\n#[allow(dead_code)] const V: usize = {variant};\n"
                )
            };
            fs::write(&src, format!("{STUB}{pad}")).unwrap();
            let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
            let out = Command::new(rustc)
                .arg("--edition=2021")
                .arg("-o")
                .arg(&exe)
                .arg(&src)
                .output()
                .expect("rustc builds the suite, so it is there to build the stub");
            assert!(out.status.success(), "{}", text(&out.stderr));
            exe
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
        self.trace.iter().filter(|l| l.contains(needle)).count()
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
    /// A directory first on PATH, holding a `git` stub when the test installs
    /// one.
    bin: PathBuf,
    task: String,
    seq: std::cell::Cell<usize>,
}

impl Fixture {
    /// A repository with a corpus and one task, committed. With `off`, every
    /// ank run of the setup has the cache switched off, so none is written.
    fn new(what: &str, off: bool) -> Fixture {
        let root = scratch::dir(&format!("git-cache-{what}"));
        let repo = root.join("repo");
        let bin = root.join("bin");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let mut f = Fixture {
            root,
            repo,
            bin,
            task: String::new(),
            seq: std::cell::Cell::new(0),
        };
        f.git(&["init", "-q", "-b", "main"]);
        f.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        let extra: Vec<(&str, String)> = if off {
            vec![("GIT_CEILING_DIRECTORIES", f.ceiling())]
        } else {
            vec![]
        };
        let out = f.ank_in(&f.repo.clone(), &["init"], &extra, None);
        assert!(out.status.success(), "init: {}", text(&out.stderr));
        let out = f.ank_in(
            &f.repo.clone(),
            &[
                "new",
                "task",
                "--title",
                "a cached task",
                "--scope",
                "src/a.rs",
                "--criteria",
                "the cache is kept",
                "--no-verify",
            ],
            &extra,
            None,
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
        f
    }

    /// A ceiling that stops no discovery: a directory that is not an ancestor
    /// of anything here.
    fn ceiling(&self) -> String {
        self.root
            .join("no-such-ceiling")
            .to_string_lossy()
            .to_string()
    }

    fn path_var(&self) -> std::ffi::OsString {
        let mut dirs = vec![self.bin.clone()];
        dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        std::env::join_paths(dirs).unwrap()
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let config = isolated_git_config();
        let tmp = scratch::root();
        let mut c = Command::new(program);
        c.env("GIT_CONFIG_GLOBAL", config)
            .env("GIT_CONFIG_SYSTEM", config)
            .env("ANK_AGENT", AGENT)
            .env("PATH", self.path_var())
            .env("STUB_REAL_GIT", real_git())
            .env("TMPDIR", tmp)
            .env("TMP", tmp)
            .env("TEMP", tmp)
            .env_remove("GIT_TRACE")
            .env_remove("STUB_GIT_VERSION")
            .env_remove("EDITOR")
            .env_remove("VISUAL")
            .current_dir(dir);
        for v in OFF {
            c.env_remove(v);
        }
        c
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        let out = self
            .command(real_git().to_str().unwrap(), dir)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
        text(&out.stdout).trim().to_string()
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.repo.clone(), args)
    }

    fn ank_in(
        &self,
        dir: &Path,
        args: &[&str],
        env: &[(&str, String)],
        trace: Option<&Path>,
    ) -> Output {
        let mut c = self.command(ANK, dir);
        c.args(args);
        for (k, v) in env {
            c.env(k, v);
        }
        if let Some(t) = trace {
            c.env("GIT_TRACE", t);
        }
        c.output().expect("the binary must have been built")
    }

    /// One traced invocation in `dir`.
    fn run_in(&self, dir: &Path, args: &[&str], env: &[(&str, String)]) -> Run {
        let n = self.seq.get();
        self.seq.set(n + 1);
        let trace = self.root.join(format!("trace-{n}"));
        let out = self.ank_in(dir, args, env, Some(&trace));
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

    fn run(&self, args: &[&str]) -> Run {
        self.run_in(&self.repo.clone(), args, &[])
    }

    fn run_env(&self, args: &[&str], env: &[(&str, String)]) -> Run {
        self.run_in(&self.repo.clone(), args, env)
    }

    /// The stub, copied (never linked: each test may change its copy's times)
    /// into a file of this fixture.
    fn stub_copy(&self, variant: usize, name: &str) -> PathBuf {
        let p = self.root.join(format!("{name}{EXE}"));
        fs::copy(stub(variant), &p).unwrap();
        p
    }

    fn installed_git(&self) -> PathBuf {
        self.bin.join(format!("git{EXE}"))
    }
}

/// Sets a file's modification time without opening it for writing: a write
/// handle on an executable another thread may be spawning is what ETXTBSY is
/// made of.
fn set_mtime(path: &Path, when: SystemTime) {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_WRITE_ATTRIBUTES
        fs::OpenOptions::new()
            .access_mode(0x100)
            .open(path)
            .unwrap()
    };
    #[cfg(not(windows))]
    let file = fs::File::open(path).unwrap();
    file.set_modified(when).unwrap();
}

fn mtime(path: &Path) -> SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

/// A different modification time, an hour before the one the file has.
fn backdate(path: &Path) {
    set_mtime(path, mtime(path) - Duration::from_secs(3600));
}

/// The verbs the criterion names, as this fixture spells them.
fn verbs(task: &str) -> Vec<Vec<String>> {
    [
        vec!["status"],
        vec!["context"],
        vec!["show", task],
        vec!["find", "cached"],
        vec!["recall", "a cached task"],
        vec!["log", task],
        vec!["scope", "src/a.rs"],
        vec!["graph"],
        vec!["check"],
    ]
    .into_iter()
    .map(|v| v.into_iter().map(str::to_string).collect())
    .collect()
}

/// Every verb of the criterion, in `dir`: warm, it asks neither question, so
/// two processes fewer than with the cache switched off, and it prints the
/// same bytes and exits the same.
fn assert_warm_verbs(f: &Fixture, dir: &Path) {
    for verb in verbs(&f.task) {
        let args: Vec<&str> = verb.iter().map(String::as_str).collect();
        // Cold, the first: it writes the cache.
        f.run_in(dir, &args, &[]);
        let off = f.run_in(dir, &args, &[("GIT_CEILING_DIRECTORIES", f.ceiling())]);
        let warm = f.run_in(dir, &args, &[]);
        assert_eq!(
            warm.answer(),
            off.answer(),
            "{verb:?}: warm and uncached print different bytes"
        );
        assert_eq!(
            off.calls(VERSION_CALL),
            1,
            "{verb:?} uncached: {:#?}",
            off.trace
        );
        assert_eq!(
            off.calls(DIRS_CALL),
            1,
            "{verb:?} uncached: {:#?}",
            off.trace
        );
        assert_eq!(
            warm.calls(VERSION_CALL),
            0,
            "{verb:?} warm: {:#?}",
            warm.trace
        );
        assert_eq!(warm.calls(DIRS_CALL), 0, "{verb:?} warm: {:#?}", warm.trace);
        assert_eq!(
            warm.processes() + 2,
            off.processes(),
            "{verb:?}: warm {:#?}\nuncached {:#?}",
            warm.trace,
            off.trace
        );
    }
}

#[test]
fn every_read_verb_warm_asks_git_neither_its_version_nor_its_directories() {
    let f = Fixture::new("verbs", false);
    let repo = f.repo.clone();
    assert_warm_verbs(&f, &repo);
}

#[test]
fn every_read_verb_warm_in_a_worktree_asks_neither_and_prints_the_same() {
    let f = Fixture::new("worktree-verbs", false);
    let wt = f.root.join("wt");
    f.git(&["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]);
    assert_warm_verbs(&f, &wt);
}

/// Warm, then the cache must be asked again: both questions reappear.
fn assert_asks_again(f: &Fixture, dir: &Path, what: &str, change: impl FnOnce()) {
    f.run_in(dir, &["status"], &[]);
    let warm = f.run_in(dir, &["status"], &[]);
    assert_eq!(
        warm.calls(DIRS_CALL),
        0,
        "{what}: not warm: {:#?}",
        warm.trace
    );
    change();
    let after = f.run_in(dir, &["status"], &[]);
    assert_eq!(
        after.calls(DIRS_CALL),
        1,
        "{what}: the directories were taken from a stale cache: {:#?}",
        after.trace
    );
}

#[test]
fn the_git_on_path_replaced_by_another_size_asks_its_version_again() {
    let f = Fixture::new("git-size", false);
    let a = f.stub_copy(0, "stub-a");
    let b = f.stub_copy(1, "stub-b");
    fs::rename(&a, f.installed_git()).unwrap();
    f.run(&["status"]);
    let warm = f.run(&["status"]);
    assert_eq!(warm.calls(VERSION_CALL), 0, "not warm: {:#?}", warm.trace);
    fs::rename(&b, f.installed_git()).unwrap();
    let after = f.run(&["status"]);
    assert_eq!(
        after.calls(VERSION_CALL),
        1,
        "a git of another size answered from the cache: {:#?}",
        after.trace
    );
}

#[test]
fn the_git_on_path_with_another_mtime_asks_its_version_again() {
    let f = Fixture::new("git-mtime", false);
    let a = f.stub_copy(0, "stub-a");
    fs::rename(&a, f.installed_git()).unwrap();
    f.run(&["status"]);
    let warm = f.run(&["status"]);
    assert_eq!(warm.calls(VERSION_CALL), 0, "not warm: {:#?}", warm.trace);
    backdate(&f.installed_git());
    let after = f.run(&["status"]);
    assert_eq!(
        after.calls(VERSION_CALL),
        1,
        "a git with another mtime answered from the cache: {:#?}",
        after.trace
    );
}

/// Same size, same mtime, another file: only the inode says so, and std has
/// no inode on Windows.
#[cfg(unix)]
#[test]
fn the_git_on_path_replaced_by_another_inode_asks_its_version_again() {
    let f = Fixture::new("git-inode", false);
    let a = f.stub_copy(0, "stub-a");
    let twin = f.stub_copy(0, "stub-twin");
    set_mtime(&twin, mtime(&a));
    fs::rename(&a, f.installed_git()).unwrap();
    f.run(&["status"]);
    let warm = f.run(&["status"]);
    assert_eq!(warm.calls(VERSION_CALL), 0, "not warm: {:#?}", warm.trace);
    fs::rename(&twin, f.installed_git()).unwrap();
    let after = f.run(&["status"]);
    assert_eq!(
        after.calls(VERSION_CALL),
        1,
        "a git of another inode answered from the cache: {:#?}",
        after.trace
    );
}

/// What the version is for: a git replaced by one under the floor is refused
/// by the coordination half of check, not answered for by the old version.
#[test]
fn a_git_replaced_by_one_too_old_is_seen_as_too_old() {
    let f = Fixture::new("git-too-old", false);
    let a = f.stub_copy(0, "stub-a");
    let b = f.stub_copy(1, "stub-b");
    fs::rename(&a, f.installed_git()).unwrap();
    let before = f.run(&["claim", &f.task]);
    assert_eq!(before.code, Some(0), "claim: {}", before.stderr);
    f.run(&["release", &f.task, "--reason", "measuring"]);
    fs::rename(&b, f.installed_git()).unwrap();
    let after = f.run_env(
        &["claim", &f.task],
        &[("STUB_GIT_VERSION", "2.20.0".into())],
    );
    assert_eq!(after.code, Some(9), "{after:#?}");
    assert!(after.stderr.contains("2.20 too old"), "{}", after.stderr);
}

#[test]
fn the_git_directory_replaced_asks_the_directories_again() {
    let f = Fixture::new("dotgit-replaced", false);
    let repo = f.repo.clone();
    assert_asks_again(&f, &repo, ".git replaced", || {
        let old = f.root.join("old-dotgit");
        fs::rename(repo.join(".git"), &old).unwrap();
        copy_dir(&old, &repo.join(".git"));
    });
}

#[test]
fn the_repository_moved_is_answered_where_it_now_is() {
    let f = Fixture::new("repo-moved", false);
    f.run(&["status"]);
    f.run(&["status"]);
    let moved = f.root.join("moved");
    fs::rename(&f.repo, &moved).unwrap();
    let after = f.run_in(&moved, &["status"], &[]);
    assert_eq!(after.calls(DIRS_CALL), 1, "{:#?}", after.trace);
    let off = f.run_in(
        &moved,
        &["status"],
        &[("GIT_CEILING_DIRECTORIES", f.ceiling())],
    );
    let warm = f.run_in(&moved, &["status"], &[]);
    assert_eq!(warm.answer(), off.answer());
}

#[test]
fn the_git_directory_moved_away_leaves_no_repository_behind() {
    let f = Fixture::new("dotgit-moved", false);
    f.run(&["status"]);
    let warm = f.run(&["claim", &f.task]);
    assert_eq!(warm.code, Some(0), "{}", warm.stderr);
    fs::rename(f.repo.join(".git"), f.root.join("away")).unwrap();
    let after = f.run(&["log", &f.task, "a note"]);
    assert_eq!(after.code, Some(9), "{after:#?}");
    assert!(
        after.stderr.contains("not inside a git repository"),
        "{}",
        after.stderr
    );
}

/// The worktree's administrative files, in `.git/worktrees/<name>/`.
fn worktree_admin(f: &Fixture, wt: &Path) -> PathBuf {
    let dotgit = fs::read_to_string(wt.join(".git")).unwrap();
    let p = PathBuf::from(dotgit.trim().strip_prefix("gitdir: ").unwrap());
    if p.is_absolute() { p } else { wt.join(p) }
        .canonicalize()
        .unwrap_or_else(|_| f.repo.join(".git/worktrees/wt"))
}

fn rewrite(path: &Path) {
    let body = fs::read(path).unwrap();
    let tmp = path.with_extension("rewrite");
    fs::write(&tmp, &body).unwrap();
    fs::rename(&tmp, path).unwrap();
    backdate(path);
}

#[test]
fn a_worktree_gitdir_file_rewritten_asks_the_directories_again() {
    let f = Fixture::new("wt-gitdir", false);
    let wt = f.root.join("wt");
    f.git(&["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]);
    let admin = worktree_admin(&f, &wt);
    assert_asks_again(&f, &wt, "gitdir rewritten", || {
        rewrite(&admin.join("gitdir"))
    });
}

#[test]
fn a_worktree_commondir_file_rewritten_asks_the_directories_again() {
    let f = Fixture::new("wt-commondir", false);
    let wt = f.root.join("wt");
    f.git(&["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]);
    let admin = worktree_admin(&f, &wt);
    assert_asks_again(&f, &wt, "commondir rewritten", || {
        rewrite(&admin.join("commondir"))
    });
}

#[test]
fn a_worktree_dotgit_file_rewritten_asks_the_directories_again() {
    let f = Fixture::new("wt-dotgit", false);
    let wt = f.root.join("wt");
    f.git(&["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]);
    let dotgit = wt.join(".git");
    assert_asks_again(&f, &wt, ".git file rewritten", || rewrite(&dotgit));
}

fn value(f: &Fixture, var: &str) -> String {
    match var {
        "GIT_DIR" | "GIT_COMMON_DIR" => f.repo.join(".git").to_string_lossy().to_string(),
        "GIT_WORK_TREE" => f.repo.to_string_lossy().to_string(),
        _ => f.ceiling(),
    }
}

/// Warm, and still both questions are asked while any of the four is set.
#[test]
fn under_a_git_location_variable_a_warm_cache_is_not_read() {
    let f = Fixture::new("off-read", false);
    f.run(&["status"]);
    let warm = f.run(&["status"]);
    assert_eq!(warm.calls(DIRS_CALL), 0, "not warm: {:#?}", warm.trace);
    for var in OFF {
        let mut env = vec![(var, value(&f, var))];
        if var == "GIT_WORK_TREE" {
            // GIT_WORK_TREE alone is not how git is told where a repository
            // is; it goes with GIT_DIR.
            env.push(("GIT_DIR", value(&f, "GIT_DIR")));
        }
        let off = f.run_env(&["status"], &env);
        assert_eq!(off.calls(VERSION_CALL), 1, "{var}: {:#?}", off.trace);
        assert_eq!(off.calls(DIRS_CALL), 1, "{var}: {:#?}", off.trace);
    }
}

/// Cold, under each of the four, and the next plain run is still cold.
#[test]
fn under_a_git_location_variable_no_cache_is_written() {
    for var in OFF {
        let f = Fixture::new(&format!("off-write-{var}"), true);
        let mut env = vec![(var, value(&f, var))];
        if var == "GIT_WORK_TREE" {
            env.push(("GIT_DIR", value(&f, "GIT_DIR")));
        }
        f.run_env(&["status"], &env);
        f.run_env(&["check"], &env);
        let plain = f.run(&["status"]);
        assert_eq!(plain.calls(VERSION_CALL), 1, "{var}: {:#?}", plain.trace);
        assert_eq!(plain.calls(DIRS_CALL), 1, "{var}: {:#?}", plain.trace);
    }
}

fn cache_file(dir: &Path) -> PathBuf {
    dir.join(".git").join("ank").join("git-cache")
}

#[test]
fn a_corrupt_cache_file_is_ignored_and_rewritten() {
    let f = Fixture::new("corrupt", false);
    f.run(&["status"]);
    let file = cache_file(&f.repo);
    assert!(file.is_file(), "no cache at {}", file.display());
    let off = f.run_env(&["status"], &[("GIT_CEILING_DIRECTORIES", f.ceiling())]);
    for garbage in [
        &b"\xff\xfe\x00not a cache\n\tat all"[..],
        b"",
        b"ank git cache 1\nversion\n",
        b"ank git cache 1\ndirs\tx\ty\n\n\n\t\t\t\t\t\t\t\n",
    ] {
        fs::write(&file, garbage).unwrap();
        let corrupt = f.run(&["status"]);
        assert_eq!(corrupt.answer(), off.answer(), "{garbage:?}");
        assert_eq!(
            corrupt.calls(DIRS_CALL),
            1,
            "{garbage:?}: {:#?}",
            corrupt.trace
        );
        let rewritten = f.run(&["status"]);
        assert_eq!(
            rewritten.calls(VERSION_CALL),
            0,
            "{garbage:?}: {:#?}",
            rewritten.trace
        );
        assert_eq!(
            rewritten.calls(DIRS_CALL),
            0,
            "{garbage:?}: {:#?}",
            rewritten.trace
        );
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_cache_file_is_ignored_and_rewritten() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("unreadable", false);
    f.run(&["status"]);
    let file = cache_file(&f.repo);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&file).is_ok() {
        // Running as root: nothing is unreadable to us.
        return;
    }
    let off = f.run_env(&["status"], &[("GIT_CEILING_DIRECTORIES", f.ceiling())]);
    let unreadable = f.run(&["status"]);
    assert_eq!(unreadable.answer(), off.answer());
    let rewritten = f.run(&["status"]);
    assert_eq!(rewritten.calls(DIRS_CALL), 0, "{:#?}", rewritten.trace);
}

#[test]
fn a_cache_path_that_cannot_be_written_is_never_an_error() {
    let f = Fixture::new("unwritable", true);
    let file = cache_file(&f.repo);
    fs::create_dir_all(&file).unwrap();
    fs::write(file.join("in-the-way"), "x").unwrap();
    let off = f.run_env(&["status"], &[("GIT_CEILING_DIRECTORIES", f.ceiling())]);
    let first = f.run(&["status"]);
    let second = f.run(&["status"]);
    assert_eq!(first.answer(), off.answer());
    assert_eq!(second.answer(), off.answer());
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let p = entry.path();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&p, &dest);
        } else {
            fs::copy(&p, &dest).unwrap();
        }
    }
}
