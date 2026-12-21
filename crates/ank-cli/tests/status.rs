//! `status` pays for the answer it gives (ADR-f3d1dea65d84), through the binary.
//!
//! The verb used to walk both storage layouts and parse every entity file in
//! the corpus so that two integers could be printed. What it does now is ask
//! the index, which already holds the parse, and pay the full price only when
//! the state the answer depends on has moved. Both halves of that sentence are
//! tested here, and the second is the one that matters: **a cache whose key is
//! wrong makes the verb lie**, and every test below that changes something and
//! asserts the counters moved is a test of the key rather than of the speed.
//!
//! Through the binary, and it has to be. The cost is a process cost — an index
//! opened, git run, a corpus walked or not walked — and the measurement of it
//! is only honest at the surface a reader actually uses. An integration test is
//! also the only place `CARGO_BIN_EXE_ank` is defined (`ank-cli` has no library
//! target), so there is no unit test that could spawn it even if we wanted one.

use crate::scratch;

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Barrier, OnceLock};

const ANK: &str = env!("CARGO_BIN_EXE_ank");

/// A corpus of at least this many entities, which is what the criterion asks
/// the measurement to be made on: below a thousand, a walk of every file is
/// cheap enough that a verb doing it looks like a verb that does not.
const ENTITIES: usize = 1000;

/// What every test that is not about the cost builds instead.
///
/// **The size is the measurement's, not the behaviour's.** Whether a counter
/// follows an edit is the same question over eight entities as over a thousand,
/// and building a thousand of them six times over made the one test that does
/// measure something share a disk with five that did not — which is a
/// measurement of cargo's parallelism.
const FEW: usize = 8;

/// An identifier outside any fixture, for the tests that add one.
const SPARE: usize = 90_000;

/// Where the claims on tasks no branch carries start numbering: past [`SPARE`]
/// and past any corpus a fixture builds, so not one of them names a task.
const FOREIGN: usize = 200_000;

/// The plane the criterion is measured over: five hundred coordination refs.
const REFS: usize = 500;

/// An expiry no run of this suite reaches, so every seeded claim is a live one.
const LIVE: &str = "2099-01-01T00:00:00Z";

/// The plane the signature measurement is over: ratified decisions, on the
/// corpus that carries many of them.
const RATIFICATIONS: usize = 24;

/// How much smaller the other corpus is. The criterion asks for a factor of at
/// least three between the two, because two counts that are equal over a
/// difference of one prove nothing about a count that grows.
const FACTOR: usize = 6;

/// A `gpgsig` header no keyring produced and none can check, ending its own
/// line so that the blank line after it is the one that opens the message.
///
/// A signed commit carries this header whatever the format — `gpgsig-sha256` in
/// a SHA-256 repository, and an SSH signature uses the same key — and it is the
/// only thing that tells a commit nobody signed apart from one this machine
/// cannot verify. What is inside it is deliberately not decodable: the fixture
/// is about the header being *there*, and a runner with gpg and one without
/// reach the same verdict over bytes gpg cannot make sense of.
const FORGED_SIGNATURE: &str = concat!(
    "gpgsig -----BEGIN PGP SIGNATURE-----\n",
    " \n",
    " bm90IGEgc2lnbmF0dXJl\n",
    " -----END PGP SIGNATURE-----\n",
);

/// What git prefixes the argument list of every process it starts with, under
/// `GIT_TRACE`.
const MARK: &str = "trace: built-in: git ";

/// git's global and system configuration, for every process this suite spawns.
///
/// The same isolation `tests/cli.rs` explains at length: a machine that signs
/// commits by default would otherwise decide whether these fixtures can commit
/// at all. Written positively rather than left to a default, so the fixture
/// declares what it depends on.
fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::root().join(format!("ank-status-it-gitconfig-{}", std::process::id()));
        std::fs::write(&p, "[commit]\n\tgpgsign = false\n").unwrap();
        p
    })
    .as_path()
}

/// Every process this suite starts, git or the binary.
///
/// **Neither of git-for-Windows' path conversion switches is inherited.** An
/// agent's Git Bash exports `MSYS_NO_PATHCONV` or `MSYS2_ARG_CONV_EXCL`, and
/// with either set git reads a `file:///C:/...` remote as the literal path
/// `/C:/...` and refuses it (TASK-143a310de8b6). The level 1 fixture below
/// reaches its origin over `file://`, and whether it can do so is not the
/// shell's to decide.
fn spawn(program: impl AsRef<OsStr>) -> Command {
    let mut c = Command::new(program);
    let config = isolated_git_config();
    c.env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_SYSTEM", config)
        .env_remove("MSYS_NO_PATHCONV")
        .env_remove("MSYS2_ARG_CONV_EXCL");
    c
}

/// A repository carrying a corpus of `ENTITIES` tasks.
///
/// The entity files are written rather than claimed into existence: a thousand
/// invocations of `ank new task` would cost a thousand processes to build a
/// fixture whose only interesting property is its size. What the tests below
/// assert is always asked of the binary; only the corpus is forged.
struct Corpus(PathBuf);

impl Corpus {
    /// A corpus small enough that building it is not itself the experiment.
    fn new() -> Corpus {
        Corpus::of(FEW)
    }

    fn of(entities: usize) -> Corpus {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let p = scratch::root().join(format!(
            "ank-status-it-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(p.join(".ank/entities")).unwrap();
        let c = Corpus(p);
        c.git(&["init", "-q", "-b", "main"]);
        c.git(&["config", "user.email", "test@ank.local"]);
        c.git(&["config", "user.name", "Test"]);
        c.git(&["config", "core.autocrlf", "false"]);
        c.git(&["config", "commit.gpgsign", "false"]);
        // Maintenance off. This suite counts the processes a verb starts and
        // fingerprints what it leaves behind, and git repacking a thousand-
        // entity corpus behind the test moves both (TASK-fc6bef21e268).
        c.git(&["config", "gc.auto", "0"]);
        c.git(&["config", "maintenance.auto", "false"]);
        std::fs::write(
            c.0.join(".ank/config.yml"),
            "schema: 1\nclaim_ttl_max: 2h\ndefault_branch: main\n",
        )
        .unwrap();
        // The index is derived, disposable and gitignored (§6). A fixture that
        // tracked it would turn the commit below into a commit of a cache.
        std::fs::write(c.0.join(".gitignore"), ".ank/index.db*\n").unwrap();
        // A file the seeded scopes actually match. Without it every task in the
        // corpus is attached to nothing, which is a thousand dead-scope signals
        // and a thousand walks of git history to explain them — a fixture that
        // measures a defect it invented.
        std::fs::create_dir_all(c.0.join("src")).unwrap();
        std::fs::write(c.0.join("src/lib.rs"), "// seed\n").unwrap();
        for i in 0..entities {
            c.seed_task(&id(i), "open");
        }
        // Committed, because the drift comparison is against the default branch
        // and a corpus that was never committed is one every entity differs
        // from — a thousand signals about a state the fixture did not mean.
        c.git(&["add", "-A"]);
        c.git(&["commit", "-qm", "seed"]);
        c
    }

    fn git(&self, args: &[&str]) -> String {
        let out = spawn("git")
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("git must be installed: it is a hard dependency");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn ank(&self, args: &[&str]) -> Output {
        spawn(ANK)
            .args(args)
            .current_dir(&self.0)
            .env("ANK_AGENT", "reader@fixture")
            .output()
            .expect("the binary under test must run")
    }

    /// The document, with a run that failed reported rather than parsed.
    fn json(&self, args: &[&str]) -> String {
        let out = self.ank(args);
        // `check` exits 8 on findings and that is not a failure here: a corpus
        // with signals is the corpus these tests are about.
        let code = out.status.code().expect("the process exits, not signals");
        assert!(
            code == 0 || code == 8,
            "ank {args:?} exited {code}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    fn counters(&self) -> (u64, u64) {
        let doc = self.json(&["status", "--json"]);
        (number(&doc, "\"faults\":"), number(&doc, "\"signals\":"))
    }

    fn entity(&self, id: &str) -> PathBuf {
        self.0.join(".ank/entities").join(format!("{id}.md"))
    }

    fn seed_task(&self, id: &str, status: &str) {
        std::fs::write(
            self.entity(id),
            format!(
                "---\nid: {id}\ntype: task\nslug: example\ntitle: Example task\n\
                 created: 2026-07-28T00:00:00Z\nstatus: {status}\nscope:\n  - src/**\n\
                 blocked_by: []\ndone_criteria: |\n  It works.\ncriteria_by: creator\n\
                 schema: 1\nversion: 1\n---\n\nFree body.\n"
            ),
        )
        .unwrap();
    }

    /// Writes a claim record straight onto its ref, touching no file.
    ///
    /// **The whole of the refs half of the key rests on this being possible.**
    /// `ank claim` moves the task file as well as the ref, so a test built on
    /// it could never say which of the two the answer had followed. A record
    /// written here changes `refs/ank/*` and nothing else, which is exactly the
    /// state the check reads out of the refs and out of no file at all.
    fn seed_claim(&self, id: &str, expires: &str) {
        let record = format!(
            "state: claim\nholder: someone@elsewhere\ntask: {id}\n\
             claimed: 2026-07-28T00:00:00Z\nexpires: {expires}\ncriteria: abcdefabcdefabcd\n\
             constraints: abcdefabcdefabcd\n"
        );
        let mut child = spawn("git")
            .current_dir(&self.0)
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
        self.git(&["update-ref", &format!("refs/ank/claims/{id}"), &blob]);
    }

    /// `count` claim refs, written in two processes rather than two each.
    ///
    /// The plane the criterion names carries five hundred of them, and a
    /// fixture that spawned a thousand processes to build one would spend more
    /// on the forging than on the measurement. `hash-object --stdin-paths`
    /// writes every blob in one process and answers one name per line in order;
    /// `update-ref --stdin` creates every ref in one transaction. Neither is a
    /// shortcut around the state: what lands is exactly what [`seed_claim`]
    /// lands, ref for ref.
    ///
    /// [`seed_claim`]: Corpus::seed_claim
    fn seed_claims(&self, count: usize) {
        self.seed_claims_from(0, count);
    }

    /// `count` claims on tasks neither the corpus nor any branch carries: the
    /// refs another worktree holds on tasks it created and has not merged.
    fn seed_foreign_claims(&self, count: usize) {
        self.seed_claims_from(FOREIGN, count);
    }

    fn seed_claims_from(&self, first: usize, count: usize) {
        self.seed_records_from("refs/ank/claims/", first, count, |id| {
            format!(
                "state: claim\nholder: someone@elsewhere\ntask: {id}\n\
                 claimed: 2026-07-28T00:00:00Z\nexpires: {LIVE}\ncriteria: abcdefabcdefabcd\n\
                 constraints: abcdefabcdefabcd\n"
            )
        });
    }

    /// `count` detached proof refs, on the terms [`seed_claims`] writes claims:
    /// the record `attest --detached` writes, two processes for all of them.
    ///
    /// [`seed_claims`]: Corpus::seed_claims
    fn seed_proofs(&self, count: usize) {
        self.seed_records("refs/ank/proof/", count, |id| {
            format!(
                "state: proof\ntask: {id}\nproofs:\n- identity: process:github-actions\n  \
                 attested: '2026-07-30T00:00:00Z'\n  proof:\n    type: test\n    \
                 ref: ci-run-4242\n"
            )
        });
    }

    /// One record per seeded id under `namespace`, every blob in one process and
    /// every ref in one transaction.
    fn seed_records(&self, namespace: &str, count: usize, record: impl Fn(&str) -> String) {
        self.seed_records_from(namespace, 0, count, record);
    }

    /// The same records, for the ids numbered from `first`.
    fn seed_records_from(
        &self,
        namespace: &str,
        first: usize,
        count: usize,
        record: impl Fn(&str) -> String,
    ) {
        let dir = self.0.join("records");
        std::fs::create_dir_all(&dir).unwrap();
        let mut paths = String::new();
        let mut ids = Vec::new();
        for n in first..first + count {
            let id = id(n);
            let path = dir.join(&id);
            std::fs::write(&path, record(&id)).unwrap();
            paths.push_str(&path.display().to_string());
            paths.push('\n');
            ids.push(id);
        }
        let blobs = self.stdin_git(&["hash-object", "-w", "--stdin-paths"], &paths);
        let mut plan = String::new();
        for (id, blob) in ids.iter().zip(blobs.lines()) {
            plan.push_str(&format!("create {namespace}{id} {}\n", blob.trim()));
        }
        self.stdin_git(&["update-ref", "--stdin"], &plan);
        // The records are a fixture input, not corpus content: left in the tree
        // they would be untracked files under a corpus every drift comparison
        // reads.
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `count` ratified decisions, half of them ratified by a commit carrying a
    /// signature header and half by a commit carrying none.
    ///
    /// **The commits are written as objects rather than committed**, and that
    /// is what makes the signed half possible at all: a header no keyring can
    /// produce on demand is one `hash-object -t commit` writes verbatim. It is
    /// the same act `git commit` performs — a tree, a parent, the message — and
    /// the branch is moved onto the chain at the end, over the tree it already
    /// had, so nothing in the worktree differs from what `main` carries.
    ///
    /// The two halves are the two answers `commit_carries_signature` exists to
    /// tell apart: `%G?` says `N` for both a commit nobody signed and a
    /// signature git could not attempt, and only the object says which. The
    /// forged block is deliberately not decodable — whether gpg is installed on
    /// the runner, and what it makes of the bytes, decides nothing here, because
    /// the statuses it can reach for them (`N` with the header there, `E`) are
    /// the same verdict.
    fn seed_ratifications(&self, count: usize) {
        // A file the decisions' scope matches, outside the one the seeded tasks
        // carry: a scope matching nothing is a dead scope, and a scope shared
        // with an open task charges its constraint to that task's budget. This
        // fixture means neither.
        std::fs::create_dir_all(self.0.join("doc")).unwrap();
        std::fs::write(self.0.join("doc/note.md"), "// seed\n").unwrap();
        // Declared, or every verdict is `None`: with no key under `signers:`,
        // §8's advisory mode is what `signature_state` answers, and it answers
        // it before it ever asks about a commit.
        let config = std::fs::read_to_string(self.0.join(".ank/config.yml")).unwrap();
        std::fs::write(
            self.0.join(".ank/config.yml"),
            format!(
                "{config}signers:\n  marie@example.org:\n    keys:\n      \
                 - key: gpg 0123456789ABCDEF0123456789ABCDEF01234567\n"
            ),
        )
        .unwrap();
        for n in 0..count {
            let id = adr_id(n);
            std::fs::write(
                self.entity(&id),
                format!(
                    "---\nid: {id}\ntype: adr\nslug: example\ntitle: A decision\n\
                     created: 2026-07-20T00:00:00Z\nstatus: accepted\nratified: {anchor}\n\
                     scope:\n  - doc/**\nconstraint: |\n  Decision {n} binds doc.\n\
                     schema: 1\nversion: 1\n---\n\nWhy.\n",
                    anchor = anchor(n)
                ),
            )
            .unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "decisions"]);

        // One tree for the whole chain, which is HEAD's: a ratification records
        // the anchor in its message, and these carry no write of their own.
        let tree = self.git(&["rev-parse", "HEAD^{tree}"]);
        let mut parent = self.git(&["rev-parse", "HEAD"]);
        for n in 0..count {
            let id = adr_id(n);
            let signed = n % 2 == 0;
            let header = if signed { FORGED_SIGNATURE } else { "" };
            let object = format!(
                "tree {tree}\nparent {parent}\n\
                 author Test <test@ank.local> 1753660800 +0000\n\
                 committer Test <test@ank.local> 1753660800 +0000\n{header}\n\
                 ratify {id}\n\nconstraint+scope: {anchor}\nby: human:marie\n",
                anchor = anchor(n)
            );
            parent = self
                .stdin_git(&["hash-object", "-t", "commit", "-w", "--stdin"], &object)
                .trim()
                .to_string();
        }
        self.git(&["update-ref", "refs/heads/main", &parent]);
    }

    /// A git command fed on standard input, with its standard output returned.
    fn stdin_git(&self, args: &[&str], input: &str) -> String {
        let mut child = spawn("git")
            .current_dir(&self.0)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    /// Every git process one invocation of the binary starts, in order, as the
    /// argument list git itself reports.
    ///
    /// **`GIT_TRACE` and not a shim on the `PATH`**, which is how the thirteen
    /// were first counted. A shim is a script, and a script is not what
    /// `Command::new("git")` finds on Windows — where this measurement matters
    /// most, process creation costing about 25ms there against 2-3ms on Linux.
    /// git's own trace writes one `trace: built-in:` line per process it starts,
    /// to a file, on all three platforms, and it is git saying it rather than us
    /// inferring it.
    fn git_processes(&self, args: &[&str]) -> (Vec<String>, String) {
        self.git_processes_at(&self.0, "reader@fixture", args)
    }

    /// The same count, of the binary run in `tree` under `agent`: another
    /// worktree of this repository, and another identity working in it.
    fn git_processes_at(&self, tree: &Path, agent: &str, args: &[&str]) -> (Vec<String>, String) {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let log = scratch::root().join(format!(
            "ank-status-trace-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let out = spawn(ANK)
            .args(args)
            .current_dir(tree)
            .env("ANK_AGENT", agent)
            .env("GIT_TRACE", &log)
            .output()
            .expect("the binary under test must run");
        let code = out.status.code().expect("the process exits, not signals");
        assert!(
            code == 0 || code == 8,
            "ank {args:?} exited {code}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        let started: Vec<String> = text
            .lines()
            .filter_map(|l| l.split_once(MARK))
            .map(|(_, argv)| argv.trim().to_string())
            .collect();
        if started.is_empty() {
            // A warm verb may start no git at all: the version and the
            // directories are kept in `<git dir>/ank/git-cache`
            // (TASK-032a158c2010), and `graph --json` asks nothing else. That
            // the trace can see anything is then shown by the same invocation
            // with the cache off, which asks both.
            let _ = spawn(ANK)
                .args(args)
                .current_dir(tree)
                .env("ANK_AGENT", agent)
                .env("GIT_TRACE", &log)
                .env(
                    "GIT_CEILING_DIRECTORIES",
                    scratch::root().join("no-ceiling"),
                )
                .output()
                .expect("the binary under test must run");
            let probe = std::fs::read_to_string(&log).unwrap_or_default();
            let _ = std::fs::remove_file(&log);
            assert!(
                probe.lines().any(|l| l.contains(MARK)),
                "git wrote no trace to {}: the measurement did not happen",
                log.display()
            );
        }
        (started, String::from_utf8_lossy(&out.stdout).to_string())
    }

    /// One line per refresh the invocation ran, `key=count` pairs, as the
    /// binary writes them to the file `ANK_INDEX_REFRESHED` names.
    fn refreshes(&self, args: &[&str]) -> Vec<String> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let log = scratch::root().join(format!(
            "ank-status-refreshed-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let out = spawn(ANK)
            .args(args)
            .current_dir(&self.0)
            .env("ANK_AGENT", "reader@fixture")
            .env("ANK_INDEX_REFRESHED", &log)
            .output()
            .expect("the binary under test must run");
        let code = out.status.code().expect("the process exits, not signals");
        assert!(
            code == 0 || code == 8,
            "ank {args:?} exited {code}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_file(&log);
        text.lines().map(str::to_string).collect()
    }

    fn delete_claim(&self, id: &str) {
        self.git(&["update-ref", "-d", &format!("refs/ank/claims/{id}")]);
    }
}

impl Drop for Corpus {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every git repository inside a fixture, found rather than listed.
///
/// A directory holding a `HEAD` file and an `objects` directory is one,
/// whether it is the `.git` beside a working tree or a bare corpus. Found,
/// because a list would have to be maintained, and what is being guarded
/// against is exactly a repository nobody remembered to enrol.
fn repositories_under(root: &Path) -> Vec<PathBuf> {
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

/// What git itself answers for one key of one repository, `None` when the key
/// is unset -- which is the state this asserts against, since an unset
/// `maintenance.auto` means maintenance is on.
fn config_of(git_dir: &Path, key: &str) -> Option<String> {
    let out = spawn("git")
        .arg("--git-dir")
        .arg(git_dir)
        .args(["config", "--get", key])
        .output()
        .expect("git must be installed: it is a hard dependency");
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A fixture repository is not maintained under the test.
///
/// Read back out of a freshly built fixture rather than grepped out of this
/// file, and every repository under it is found rather than named: every
/// fixture in this suite is built by `Corpus::of`, so a fifth one added below
/// is held to this without anyone remembering to enrol it.
///
/// The smallest corpus, because what is under test is the configuration `git
/// init` was followed by and not the size of what it holds.
///
/// Measured on 2026-08-30 in run 33284185681: git repacked a fixture between
/// two fingerprints of it -- `objects/maintenance.lock`, a `tmp_pack` and six
/// loose objects in the first, a multi-pack-index, two packs and `info/refs`
/// in the second -- and a test asserting that a read writes nothing failed on
/// one platform of three. Ank had written nothing (TASK-fc6bef21e268).
#[test]
fn a_fixture_repository_is_not_maintained_under_the_test() {
    let c = Corpus::of(2);
    let mut repos = repositories_under(&c.0);
    // And the bare origin a level 1 plane pushes to, which is a sibling of its
    // corpus rather than under it, and which is built by `Plane::new` and not
    // by `Corpus::of`. Its worktrees share the corpus's own configuration.
    let plane = Plane::new(Level::One, 2);
    repos.extend(repositories_under(plane.origin.as_ref().unwrap()));
    assert!(
        !repos.is_empty(),
        "no repository found under {}: this asserts nothing",
        c.0.display()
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

/// A well-formed identifier for the nth seeded task.
fn id(n: usize) -> String {
    format!("TASK-{:012x}", 0x1000_0000_0000u64 + n as u64)
}

/// A well-formed identifier for the nth seeded decision.
fn adr_id(n: usize) -> String {
    format!("ADR-{:012x}", 0x2000_0000_0000u64 + n as u64)
}

/// The anchor the nth seeded decision claims to have been ratified with.
///
/// **Not the hash of its constraint**, and it cannot be: the normalisation and
/// the hash live in the binary, this suite declares no dependency on it, and
/// re-deriving either here would be a second implementation to keep true. So
/// every seeded decision reads as altered since ratification, which is a fault
/// this fixture carries deliberately. It changes nothing the measurement below
/// asks: the freeze and the signature are two independent readings of the same
/// commit, and it is the second one that is being counted.
fn anchor(n: usize) -> String {
    format!("{:012x}", 0xabc0_0000_0000u64 + n as u64)
}

/// The number that follows `name` in a JSON document.
///
/// Read out of the bytes rather than through a parser, because this suite
/// declares no dependencies and the shape being asserted is exactly the one a
/// script matching on the key would see.
fn number(doc: &str, name: &str) -> u64 {
    let at = doc
        .find(name)
        .unwrap_or_else(|| panic!("{name} is in the document: {doc}"));
    doc[at + name.len()..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or_else(|_| panic!("{name} carries a number: {doc}"))
}

// ---------------------------------------------------------------------------
// The cost
// ---------------------------------------------------------------------------

/// Both cost claims, over one corpus, because building a thousand entities is
/// the expensive part of asking either of them.
#[test]
fn status_over_a_thousand_entities_does_the_work_it_does_over_eight() {
    let c = Corpus::of(ENTITIES);
    // Warm, which is the state the criterion measures: the index exists and
    // agrees with the files. A cold index pays for its own construction once,
    // and that cost belongs to whatever verb ran first.
    c.json(&["status", "--json"]);

    // **The work, counted, where a wall used to stand, and then a ratio**
    // (TASK-134265bd5f90, TASK-7bf31757694e). The 250ms wall measured the
    // runner: macos-15-intel took 361ms on the v0.9.2 release rehearsal, where
    // this test shares one binary with some seven hundred others. The
    // status/check ratio that outlived it measured the scheduler twice instead
    // of once, and went red on main at 207ms against 387ms (run 39220125690),
    // while the count below already caught the very mutation it guarded
    // against (LOG-f9ecbf9c2f69). What a warm status over a thousand entities
    // must not do is hash a file, index one, or run the `inspect` pass its
    // memoised verdict stands in for -- and each of those is a number.
    let refreshes = c.refreshes(&["status", "--json"]);
    let counted = |key: &str| -> Vec<u64> {
        refreshes
            .iter()
            .map(|r| number(r, &format!("{key}=")))
            .collect()
    };
    assert!(
        !refreshes.is_empty(),
        "status refreshed no index: the measurement did not happen"
    );
    assert!(
        counted("hashed").iter().all(|n| *n == 0) && counted("indexed").iter().all(|n| *n == 0),
        "a warm status read files over {ENTITIES} entities: {refreshes:#?}"
    );
    let (thousand, _) = c.git_processes(&["status", "--json"]);
    let few = Corpus::new();
    few.json(&["status", "--json"]);
    let (eight, _) = few.git_processes(&["status", "--json"]);
    assert_eq!(
        thousand, eight,
        "{ENTITIES} entities start other git than {FEW} do"
    );
    // **And the count can see what it is there to see.** A verdict whose key
    // moved is computed by `inspect`, which asks git questions a hit does not;
    // a comment in `config.yml` moves the key and nothing else.
    let config = c.0.join(".ank/config.yml");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("# the verdict key moves\n");
    std::fs::write(&config, text).unwrap();
    let (missed, _) = c.git_processes(&["status", "--json"]);
    assert!(
        missed.len() > thousand.len(),
        "a status that recomputed its verdict started no more git than one that \
         served it, so the count above cannot tell them apart: hit {thousand:#?}, \
         miss {missed:#?}"
    );
}

/// `cat-file -p <object name>`, which is a record read one process at a time.
///
/// Told apart from `cat-file -p <rev>:<path>`, which is how the index reads the
/// default branch and is a different question about a different thing.
fn reads_one_object(argv: &str) -> bool {
    argv.strip_prefix("cat-file -p ")
        .is_some_and(|name| name.len() == 40 && name.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The plane is read once, and reading it costs what it costs for one ref
/// (TASK-5690eae1e008).
///
/// **Counted, not timed, and that is the point.** The claim is about processes:
/// three readers of `refs/ank/*` inside one invocation, each enumerating the
/// namespace and then asking `cat-file` per ref, and two questions — the
/// version, the repository — asked once per caller instead of once. A count is
/// the same number on Linux, macOS and Windows, where the floor of the same
/// commit on the same runner image measured 376ms and then 612ms; a wall there
/// reports the scheduler, and nobody can act on the scheduler.
#[test]
fn status_asks_git_no_question_twice_and_reads_the_plane_in_one_batch() {
    let many = Corpus::new();
    many.seed_claims(REFS);
    // Warm, which is the state this measures: the index exists, the verdict is
    // memoised against a plane that has stopped moving, and the root commit has
    // been read. A cold run pays for all three, once, and that cost belongs to
    // whatever verb ran first.
    many.json(&["status", "--json"]);
    many.json(&["status", "--json"]);
    let (started, _) = many.git_processes(&["status", "--json"]);
    let count = |p: &dyn Fn(&str) -> bool| started.iter().filter(|a| p(a)).count();

    // Warm, neither is asked at all: both are kept in `<git dir>/ank/git-cache`
    // (TASK-032a158c2010). That each is asked once and not once per caller,
    // with the cache off, is counted on every read verb by
    // `git_cache::every_read_verb_warm_asks_git_neither_its_version_nor_its_directories`.
    assert_eq!(
        count(&|a| a == "version"),
        0,
        "the version is kept: {started:#?}"
    );
    assert_eq!(
        count(&|a| a.starts_with("rev-parse --path-format=absolute")),
        0,
        "where the repository is, is kept: {started:#?}"
    );
    // Enumerated from the ref files, in this process: no git at all
    // (TASK-b0f279b3de88). That git is asked once when the layout is one ank
    // does not read is counted in `refs_direct`.
    assert_eq!(
        count(&|a| a.starts_with("for-each-ref") && a.contains("refs/ank/")),
        0,
        "the namespace is enumerated in this process: {started:#?}"
    );
    // One batch for the records, never one process per ref: `cat-file -p <sha>`
    // is the shape of the read this replaces, and `rev-parse --verify` of a
    // claim ref is the lookup that preceded it.
    assert_eq!(
        count(&reads_one_object),
        0,
        "no record is read object by object: {started:#?}"
    );
    assert_eq!(
        count(&|a| a.starts_with("rev-parse --verify --quiet refs/ank/")),
        0,
        "no claim ref is resolved one at a time: {started:#?}"
    );
    assert_eq!(
        count(&|a| a.starts_with("rev-list --max-parents=0")),
        0,
        "the root commit is not walked for a second time: {started:#?}"
    );

    // **Five hundred refs cost exactly what one costs.** The two invocations
    // are the same invocation over a plane three orders of magnitude apart, so
    // the sequences are compared whole rather than counted: a process that
    // appeared once per ref would show up as a longer list, and one that moved
    // would show up as a different list.
    let one = Corpus::new();
    one.seed_claims(1);
    one.json(&["status", "--json"]);
    one.json(&["status", "--json"]);
    let (single, _) = one.git_processes(&["status", "--json"]);
    assert_eq!(
        started, single,
        "{REFS} coordination refs cost more git than one does"
    );
}

/// A cold status reads the default branch for every claim ref in one batch
/// (TASK-9cc3719ce9d6).
///
/// **Cold, which the test above leaves out on purpose and which is where the
/// defect was.** No index and no memoised verdict, so the pruning predicate
/// runs: for a claim on a task the checkout does not carry, it asks whether the
/// default branch carries it, and it used to ask with one `cat-file -p
/// main:<path>` per layout, per ref -- 1007 processes over five hundred refs
/// against 23 over one, at 409bb93c. The refs here name tasks no branch
/// carries, which is the case that missed the preload: another worktree's
/// claims on tasks it created and has not merged.
#[test]
fn a_cold_status_over_five_hundred_foreign_claims_starts_the_git_one_starts() {
    let many = Corpus::new();
    many.seed_foreign_claims(REFS);
    let (started, _) = many.git_processes(&["status", "--json"]);
    let one = Corpus::new();
    one.seed_foreign_claims(1);
    let (single, _) = one.git_processes(&["status", "--json"]);

    let per_entity = |a: &&String| {
        a.strip_prefix("cat-file -p ")
            .is_some_and(|name| name.contains(':') && name.ends_with(".md"))
    };
    for (list, plane) in [(&started, REFS), (&single, 1)] {
        let named: Vec<&String> = list.iter().filter(per_entity).collect();
        assert!(
            named.is_empty(),
            "a cold status over {plane} claim ref(s) read entity files one at a time: {named:#?}"
        );
    }
    assert!(
        started.len() <= single.len(),
        "a cold status over {REFS} foreign claims started {} git processes against {} over one: \
         {started:#?}",
        started.len(),
        single.len()
    );
}

/// A proof ref costs the reading verbs nothing, in processes as in bytes
/// (TASK-dd3ab6cb2dcc).
///
/// `find`, `context`, `graph` and `status` ask who holds what and which claims
/// a watcher mirrored; none of them reads an attestation. Each still reads the
/// plane in one enumeration and one batch -- the batch is fed the claims alone,
/// which `GIT_TRACE` cannot see and the damaged-record test below can -- and the
/// process list over five hundred proof refs is the list over none.
#[test]
fn the_reading_verbs_start_the_same_git_over_five_hundred_proof_refs_as_over_none() {
    // One claim in both, so both have a record to batch: a plane with nothing
    // wanted in it starts no `cat-file` at all, and the two lists would differ
    // for a reason that is not the one being measured.
    //
    // And one mirrored claim in both, which `status` reads and nobody else
    // does: a verb that asked for claims and then widened to the mirror would
    // start a second batch, and would start it only where a watcher runs.
    let none = Corpus::new();
    let many = Corpus::new();
    for c in [&none, &many] {
        c.seed_claims(1);
        c.seed_records("refs/ank/watch/origin/claims/", 1, |id| {
            format!(
                "state: claim\nholder: someone@remote\ntask: {id}\n\
                 claimed: 2026-07-28T00:00:00Z\nexpires: {LIVE}\ncriteria: abcdefabcdefabcd\n\
                 constraints: abcdefabcdefabcd\n"
            )
        });
    }
    many.seed_proofs(REFS);
    // How many times each verb reads the plane. `graph --json` answers with ids,
    // statuses and edges and returns before the coordination read the drawn
    // forest needs, so it reads none -- and zero over five hundred is zero over
    // none, which is the half of the claim it can be held to. The drawn `graph`
    // is the one that reads, and it is held to one.
    for (verb, reads) in [
        (&["find", "--json"][..], 1),
        (&["context"][..], 1),
        (&["graph", "--json"][..], 0),
        (&["graph"][..], 1),
        (&["status", "--json"][..], 1),
    ] {
        // Warm, as the status count above is: the index and the verdict are
        // built once, and that cost belongs to whatever ran first.
        for c in [&none, &many] {
            c.json(verb);
            c.json(verb);
        }
        let (bare, _) = none.git_processes(verb);
        let (loaded, _) = many.git_processes(verb);
        let count = |p: &dyn Fn(&str) -> bool| loaded.iter().filter(|a| p(a)).count();
        // The enumeration itself reads the ref files and starts no git
        // (TASK-b0f279b3de88); the batch is what is left to count.
        assert_eq!(
            count(&|a| a.starts_with("for-each-ref") && a.contains("refs/ank/")),
            0,
            "{verb:?} enumerates the namespace through git: {loaded:#?}"
        );
        assert_eq!(
            count(&|a| a == "cat-file --batch"),
            reads,
            "{verb:?} reads the plane in {reads} batch(es): {loaded:#?}"
        );
        assert_eq!(
            loaded, bare,
            "{verb:?} starts different git over {REFS} proof refs than over none"
        );
    }
}

/// A proof ref whose blob is not a record is `check`'s finding, once, and
/// never a warning of a verb that does not read proofs (TASK-dd3ab6cb2dcc).
#[test]
fn a_damaged_proof_ref_is_one_check_finding_and_no_context_warning() {
    let c = Corpus::new();
    c.seed_records("refs/ank/proof/", 1, |_| "not: [a record\n".to_string());
    let name = format!("refs/ank/proof/{}", id(0));

    let context = c.json(&["context", "--json"]);
    assert!(
        context.contains("\"warnings\":[]"),
        "context reads no proof and warns about none: {context}"
    );

    let check = c.json(&["check", "--json"]);
    let subject = format!("\"subject\":\"{name}\"");
    assert_eq!(
        check.matches(&subject).count(),
        1,
        "check reports the damaged proof ref exactly once: {check}"
    );
}

/// A ratification costs no process of its own, and the verdict is the same
/// verdict (TASK-fc0334201ccf).
///
/// **Counted over two corpora, and never timed.** `check` and `review` each
/// asked git for one commit object per ratification — forty-seven of the
/// sixty-four processes they started on this repository, one `cat-file commit`
/// per decision that has been ratified, and forty-seven is not a constant. The
/// question is one bit per commit and `cat-file --batch` answers all of them at
/// once, which is what the coordination plane already does two call sites away.
///
/// The claim is invariance and not a ceiling: what is asserted is that the two
/// counts are *equal* over corpora [`FACTOR`] apart, never that either is some
/// particular number. A ceiling would be a number to revise at every change,
/// and a duration would be a measurement of the runner — process creation costs
/// about 25ms on a Windows runner against 2-3ms on Linux, and the floor of one
/// commit on one runner image has measured 376ms and then 612ms.
///
/// And the verdicts are asserted beside the count, on both corpora, because a
/// batch that read the wrong bytes would be perfectly invariant and perfectly
/// wrong: a commit carrying a `gpgsig` header nobody can check is `Unchecked`
/// and counted for the corpus, a commit carrying none is `Absent` and a fault
/// per entity, and the batch is the only thing that now tells them apart.
#[test]
fn every_ratification_signature_is_read_in_one_batch() {
    let many = Corpus::new();
    many.seed_ratifications(RATIFICATIONS);
    let few = Corpus::new();
    few.seed_ratifications(RATIFICATIONS / FACTOR);

    // Warm, and both the same way: a cold run builds the index and asks git for
    // the signatures it has no verdict for yet, and a comparison between a cold
    // corpus and a warm one would be a comparison of two different questions.
    for c in [&many, &few] {
        c.json(&["check", "--json"]);
        c.json(&["check", "--json"]);
        c.json(&["review", "--json"]);
    }

    for verb in ["check", "review"] {
        let (over_many, _) = many.git_processes(&[verb, "--json"]);
        let (over_few, _) = few.git_processes(&[verb, "--json"]);
        assert_eq!(
            over_many.len(),
            over_few.len(),
            "{RATIFICATIONS} ratifications cost {verb} more git than \
             {} do:\nmany {over_many:#?}\nfew {over_few:#?}",
            RATIFICATIONS / FACTOR
        );
        assert_eq!(
            over_many.iter().filter(|a| reads_one_commit(a)).count(),
            0,
            "a commit is still read on its own: {over_many:#?}"
        );
    }

    // The verdicts, through the binary and on both corpora, so that neither the
    // batch nor the fallback beside it can be reading bytes that say something
    // else.
    for (c, count) in [(&many, RATIFICATIONS), (&few, RATIFICATIONS / FACTOR)] {
        let doc = c.json(&["check", "--json"]);
        let unsigned = count / 2;
        assert_eq!(
            doc.matches("its ratification commit is not signed").count(),
            unsigned,
            "{unsigned} ratifications carry no signature header: {doc}"
        );
        for n in 0..count {
            let ratified_by_a_signature = n % 2 == 0;
            let named = doc.contains(&format!(
                "\"subject\":\"{}\",\"message\":\"its ratification commit is not signed",
                adr_id(n)
            ));
            assert_eq!(
                named,
                !ratified_by_a_signature,
                "{} is reported by the object its ratification is: {doc}",
                adr_id(n)
            );
        }
        // The other half, counted once for the corpus rather than once per
        // entity, which is what `check` does with a signature it cannot check.
        assert!(
            doc.contains(&format!(
                "{} ratification signature(s) could not be checked here",
                count - unsigned
            )),
            "the signatures that are there are counted and not refused: {doc}"
        );
    }
}

/// `cat-file commit <object name>`, which is one ratification read one process
/// at a time.
fn reads_one_commit(argv: &str) -> bool {
    argv.strip_prefix("cat-file commit ")
        .is_some_and(|name| name.len() == 40 && name.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The corpus is keyed on its root commit, and the history is walked to find it
/// once per clone rather than once per invocation (TASK-5690eae1e008).
///
/// `rev-list --max-parents=0` has to traverse everything to know it has found
/// every root, so it is the one question here whose cost grows with the
/// repository. What removes it is not a smaller walk but no walk: the answer is
/// kept in the worktree's git directory, where the history that produced it
/// lives.
#[test]
fn the_root_commit_is_walked_once_and_then_read_from_where_it_was_kept() {
    let c = Corpus::new();
    // A history rather than a commit, so that a walk is something the answer
    // could have come from.
    for n in 0..20 {
        c.git(&[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            &format!("commit {n}"),
        ]);
    }
    let root = c.git(&["rev-list", "--max-parents=0", "HEAD"]);

    let walk = |a: &str| a.starts_with("rev-list --max-parents=0");
    let (cold, first) = c.git_processes(&["status", "--json"]);
    assert_eq!(
        cold.iter().filter(|a| walk(a)).count(),
        1,
        "the history is read once: {cold:#?}"
    );
    let (warm, again) = c.git_processes(&["status", "--json"]);
    assert_eq!(
        warm.iter().filter(|a| walk(a)).count(),
        0,
        "and never again: {warm:#?}"
    );

    // The same answer both times, and the one git gives.
    let keyed = format!("\"corpus\":\"{root}\"");
    assert!(first.contains(&keyed), "{keyed} is in {first}");
    assert!(again.contains(&keyed), "{keyed} is in {again}");
}

/// What the legacy ratification walk looks like in git's own trace.
fn walks_the_history(argv: &str) -> bool {
    argv.starts_with("rev-list --full-history")
}

/// The one walk of everything HEAD reaches, as against the search of one
/// path's history that a decision no walk carries falls back to: that search
/// is what answers when the walk is out of date within a process, it is asked
/// only of a decision with no `ratify` commit, and it is not what is stored.
fn walks_the_whole_history(argv: &str) -> bool {
    argv.starts_with("rev-list --full-history '--format=")
}

/// What `show` says of a decision a `ratify <id>` commit anchors.
const RATIFIED_BY_COMMIT: &str = "RATIFIED BY commit";

/// The `ratify <id>` commits are found by walking the whole history, and the
/// walk is kept in the index under HEAD's commit (TASK-813700f66d63).
///
/// Measured on this repository before the change, 2 839 commits: the walk
/// wrote 1.7 MB and was about half of a `show` that prints one file, paid
/// again by every reading verb. What a commit reaches never changes, so the
/// answer is a function of HEAD's object name and of nothing else.
#[test]
fn a_read_at_an_unchanged_head_walks_no_history_and_says_the_same() {
    let c = Corpus::new();
    c.seed_ratifications(3);
    let decision = adr_id(1);
    let reads: [&[&str]; 4] = [
        &["show", &decision],
        &["find", "decision"],
        &["context"],
        &["scope", "doc"],
    ];

    let mut walked = 0;
    for args in reads {
        let (cold, first) = c.git_processes(args);
        walked += cold.iter().filter(|a| walks_the_history(a)).count();
        let (warm, again) = c.git_processes(args);
        assert_eq!(
            warm.iter().filter(|a| walks_the_history(a)).count(),
            0,
            "ank {args:?} walks the history again at the HEAD it already walked: {warm:#?}"
        );
        assert_eq!(
            first, again,
            "ank {args:?} answers differently from the stored walk"
        );
    }
    assert_eq!(
        walked, 1,
        "the four verbs walk once between them, the first time the question is asked"
    );
    let (_, shown) = c.git_processes(&["show", &decision]);
    assert!(
        shown.contains(RATIFIED_BY_COMMIT),
        "the stored walk still carries the ratification: {shown}"
    );
}

/// The key is HEAD's commit and nothing else: a HEAD moved back off a
/// ratification stops reporting it, and the commit landing again reports it,
/// each time by a walk of the history HEAD now names.
#[test]
fn a_head_that_moved_is_walked_again_and_the_answer_follows_it() {
    let c = Corpus::new();
    c.seed_ratifications(3);
    let last = adr_id(2);
    let tip = c.git(&["rev-parse", "HEAD"]);
    let walks = |started: &[String]| {
        started
            .iter()
            .filter(|a| walks_the_whole_history(a))
            .count()
    };

    let (_, at_the_tip) = c.git_processes(&["show", &last]);
    assert!(at_the_tip.contains(RATIFIED_BY_COMMIT), "{at_the_tip}");

    // Back one commit: the last decision's `ratify` commit is the tip, so HEAD
    // no longer reaches it.
    c.git(&["update-ref", "refs/heads/main", &format!("{tip}~1")]);
    let (started, behind) = c.git_processes(&["show", &last]);
    assert_eq!(
        walks(&started),
        1,
        "a HEAD that moved is walked: {started:#?}"
    );
    assert!(
        !behind.contains(RATIFIED_BY_COMMIT),
        "a ratification HEAD does not reach is still reported, from the walk \
         of another commit: {behind}"
    );

    // And the `ratify` commit lands on HEAD.
    c.git(&["update-ref", "refs/heads/main", &tip]);
    let (started, landed) = c.git_processes(&["show", &last]);
    assert_eq!(
        walks(&started),
        1,
        "one row is kept, and it was the other commit's: {started:#?}"
    );
    assert!(
        landed.contains(RATIFIED_BY_COMMIT),
        "a ratification that landed on HEAD is not reported: {landed}"
    );
    assert_eq!(at_the_tip, landed);
}

/// `check` takes no shortcut (ADR-1556aaffe0c5): it walks on every run, and
/// what it found is what the next read is served.
#[test]
fn check_walks_the_history_every_time_and_keeps_what_it_found() {
    let c = Corpus::new();
    c.seed_ratifications(3);
    let walks = |started: &[String]| started.iter().filter(|a| walks_the_history(a)).count();

    let (first, _) = c.git_processes(&["check"]);
    assert_eq!(walks(&first), 1, "{first:#?}");
    let (second, _) = c.git_processes(&["check"]);
    assert_eq!(
        walks(&second),
        1,
        "check answered from a stored walk: {second:#?}"
    );

    let (read, shown) = c.git_processes(&["show", &adr_id(0)]);
    assert_eq!(
        walks(&read),
        0,
        "check kept nothing for the read after it: {read:#?}"
    );
    assert!(shown.contains(RATIFIED_BY_COMMIT), "{shown}");
}

/// A HEAD that names no commit has no key, so nothing is kept and the verb
/// answers as it always did.
#[test]
fn a_read_with_no_head_to_key_on_answers_all_the_same() {
    let c = Corpus::new();
    c.seed_ratifications(1);
    let (_, before) = c.git_processes(&["find", "decision"]);
    c.git(&["update-ref", "-d", "refs/heads/main"]);
    let (_, unborn) = c.git_processes(&["find", "decision"]);
    let (_, again) = c.git_processes(&["find", "decision"]);
    assert_eq!(unborn, again);
    assert!(
        unborn.contains(&adr_id(0)[..8]),
        "the decision is still found with no commit under HEAD: {unborn}"
    );
    assert_ne!(
        before, unborn,
        "the walk of the commit HEAD used to name was served to a HEAD that names none"
    );
}

// ---------------------------------------------------------------------------
// What the answer says
// ---------------------------------------------------------------------------

#[test]
fn the_counters_are_the_ones_check_reports() {
    let c = Corpus::new();
    // A task that says it is in progress with nothing holding it, so the corpus
    // carries a signal and the equality below is asserted over a number that is
    // not zero. Zero equals zero for reasons that have nothing to do with this.
    c.seed_task(&id(0), "in_progress");

    // `check` prunes and `status` does not, so the comparison is made after
    // `check` has had its chance: anything prunable is gone before either
    // number is read, and what is left is one corpus with one verdict.
    c.json(&["check", "--json"]);
    let checked = c.json(&["check", "--json"]);
    let (faults, signals) = c.counters();

    assert_eq!(faults, number(&checked, "\"faults\":"));
    assert_eq!(signals, number(&checked, "\"signals\":"));
    assert!(
        signals > 0,
        "the fixture carries a signal to compare: {checked}"
    );
}

#[test]
fn the_counters_stay_numbers_under_the_keys_they_had() {
    let c = Corpus::new();
    let doc = c.json(&["status", "--json"]);
    // The machine contract lets a document gain a field within a version and
    // never lose, rename or retype one. Speed was bought from where the answer
    // is computed, so `faults` and `signals` are still numbers, still present,
    // and still never null — which is what a caller matching on the key sees.
    for key in ["\"faults\":", "\"signals\":", "\"unmerged\":"] {
        let at = doc.find(key).unwrap_or_else(|| panic!("{key} in {doc}"));
        let value = &doc[at + key.len()..];
        assert!(
            value.starts_with(|ch: char| ch.is_ascii_digit()),
            "{key} carries a number and not {}",
            &value[..value.len().min(20)]
        );
    }
}

// ---------------------------------------------------------------------------
// The key: the files
// ---------------------------------------------------------------------------

#[test]
fn an_entity_written_edited_or_removed_moves_the_counters() {
    let c = Corpus::new();
    let (_, before) = c.counters();

    // Written: a task that says it is in progress with nothing holding it.
    c.seed_task(&id(SPARE), "in_progress");
    let (_, written) = c.counters();
    assert!(
        written > before,
        "a task in progress with no claim ref is a signal: {before} -> {written}"
    );

    // Edited: the same file, one field, and the signal it was carrying goes.
    c.seed_task(&id(SPARE), "open");
    let (_, edited) = c.counters();
    assert!(edited < written, "the edit is read: {written} -> {edited}");

    // Removed, and the corpus is the one the fixture started with — the same
    // files, byte for byte, so the same numbers to the digit.
    std::fs::remove_file(c.entity(&id(SPARE))).unwrap();
    assert_eq!(
        c.counters().1,
        before,
        "the file is gone and so is what it was signalling"
    );
}

// ---------------------------------------------------------------------------
// The key: the refs
// ---------------------------------------------------------------------------

#[test]
fn a_claim_ref_appearing_moves_the_counters_with_no_file_touched() {
    let c = Corpus::new();
    let (_, before) = c.counters();
    let files = c.git(&["status", "--porcelain"]);

    // A ref addressed to a task that does not exist. Nothing on disk moves —
    // this is the half of the corpus that lives in `refs/ank/*` and in no file
    // at all, which is why the files alone cannot be the key.
    c.seed_claim("TASK-ffffffffffff", "2099-01-01T00:00:00Z");
    let (_, orphaned) = c.counters();
    assert!(
        orphaned > before,
        "an orphan claim ref is a signal: {before} -> {orphaned}"
    );
    assert_eq!(
        files,
        c.git(&["status", "--porcelain"]),
        "the working tree is untouched, so only the refs can have said this"
    );

    c.delete_claim("TASK-ffffffffffff");
    assert_eq!(
        c.counters().1,
        before,
        "the ref is gone and so is what it was signalling"
    );
}

#[test]
fn a_claim_ref_going_stale_moves_the_counters_with_no_file_touched() {
    let c = Corpus::new();
    // The task says it is held, and a live record holds it: no signal either
    // way. Both are written by hand because what is being tested is the pair,
    // and `claim` would move the file and the ref together.
    c.seed_task(&id(0), "in_progress");
    c.seed_claim(&id(0), "2099-01-01T00:00:00Z");
    let (_, live) = c.counters();
    let files = c.git(&["status", "--porcelain"]);

    // The same ref, the same task file, an expiry in the past: this is a claim
    // that lapsed, byte for byte, and the record is the only thing that records
    // the passage of time. Forged rather than waited for — the tolerance on top
    // of the TTL is minutes, and a suite runs in one.
    c.seed_claim(&id(0), "2020-01-01T00:00:00Z");
    let (_, stale) = c.counters();
    assert!(
        stale > live,
        "an expired claim is a signal: {live} -> {stale}"
    );
    assert_eq!(
        files,
        c.git(&["status", "--porcelain"]),
        "the working tree is untouched, so only the refs can have said this"
    );

    // And back: the ref returns to live, the counter returns with it. A key
    // that only ever noticed the first change would pass everything above.
    c.seed_claim(&id(0), "2099-01-01T00:00:00Z");
    assert_eq!(c.counters().1, live, "the claim reads live again");
}

// ---------------------------------------------------------------------------
// The plane under local concurrency (TASK-24ea4fbba3df)
// ---------------------------------------------------------------------------

/// Which of the two levels that ship a fixture stands at (§7). Nothing is
/// configured: the level is whether the repository has a remote named `origin`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Level {
    /// No remote: a claim is a local ref and nothing is pushed.
    Zero,
    /// A bare `origin` reached over `file://`, which every write of the plane is
    /// pushed to.
    One,
}

/// The identity working in the nth worktree.
///
/// No slash in it, so the `--json` document carries it byte for byte and the
/// assertion below reads the holder without a parser.
fn agent(tree: usize) -> String {
    format!("agent-{tree}@plane")
}

/// A `file://` URL for a local path: the path with `file://` in front and
/// nothing else done to it, which is `file://C:/...` on Windows.
///
/// The form `tests/cli.rs` measured (TASK-143a310de8b6, TASK-5052971b8e9c): it
/// is the one that does not depend on what an agent's shell exports, where the
/// three-slash form is rewritten or refused according to `MSYS_NO_PATHCONV`.
/// [`spawn`] clears that variable as well, so the fixture holds on both counts.
fn file_url(path: &Path) -> String {
    format!("file://{}", path.to_string_lossy().replace('\\', "/"))
}

/// One repository checked out in `trees` worktrees, at `level`.
///
/// **Worktrees and not clones**, because that is the case the specification
/// makes a claim about without a remote: every worktree of one repository
/// shares `refs/ank/`, so the local compare-and-swap arbitrates them, while
/// each carries its own `index.db`. Separate clones share nothing at level 0,
/// and §7 says so.
struct Plane {
    corpus: Corpus,
    /// Every working tree, the main one first.
    trees: Vec<PathBuf>,
    /// The bare repository `origin` names, at level 1.
    origin: Option<PathBuf>,
}

impl Plane {
    fn new(level: Level, trees: usize) -> Plane {
        let corpus = Corpus::new();
        let origin = (level == Level::One).then(|| {
            let origin = corpus.0.with_extension("origin.git");
            let _ = std::fs::remove_dir_all(&origin);
            let at = origin.to_str().unwrap();
            corpus.git(&["init", "-q", "--bare", "-b", "main", at]);
            // The bare remote is a repository too, and git maintains one it is
            // not told not to (TASK-fc6bef21e268): a repack on the far side of a
            // push would add processes to the count this fixture exists for.
            corpus.git(&["-C", at, "config", "gc.auto", "0"]);
            corpus.git(&["-C", at, "config", "maintenance.auto", "false"]);
            corpus.git(&["remote", "add", "origin", &file_url(&origin)]);
            corpus.git(&["push", "-q", "origin", "main"]);
            origin
        });
        let mut paths = vec![corpus.0.clone()];
        for n in 1..trees {
            let tree = corpus.0.with_extension(format!("tree{n}"));
            let _ = std::fs::remove_dir_all(&tree);
            corpus.git(&[
                "worktree",
                "add",
                "-q",
                "-b",
                &format!("tree-{n}"),
                tree.to_str().unwrap(),
            ]);
            paths.push(tree);
        }
        Plane {
            corpus,
            trees: paths,
            origin,
        }
    }

    /// `ank <args>` in the nth worktree, under that worktree's identity.
    fn ank(&self, tree: usize, args: &[&str]) -> Output {
        spawn(ANK)
            .args(args)
            .current_dir(&self.trees[tree])
            .env("ANK_AGENT", agent(tree))
            .output()
            .expect("the binary under test must run")
    }

    /// The object `refs/ank/claims/<id>` names on `origin`, `None` when the
    /// remote carries no such ref.
    fn on_origin(&self, id: &str) -> Option<String> {
        let origin = self.origin.as_ref().expect("a level 1 plane has an origin");
        let listed = self.corpus.git(&[
            "ls-remote",
            &file_url(origin),
            &format!("refs/ank/claims/{id}"),
        ]);
        listed.split_whitespace().next().map(str::to_string)
    }
}

impl Drop for Plane {
    fn drop(&mut self) {
        for tree in self.trees.iter().skip(1) {
            let _ = std::fs::remove_dir_all(tree);
        }
        if let Some(origin) = &self.origin {
            let _ = std::fs::remove_dir_all(origin);
        }
    }
}

/// The program of every git process a trace lists, sorted.
///
/// **Not the argument lists, and not in the order they were written.** An
/// argument list carries what differs between two fixtures by construction --
/// an absolute path, a blob named after a record that holds an instant -- and
/// at level 1 the far side of a `file://` fetch or push is a child writing to
/// the same trace while the near side goes on, so the order of two lines is
/// the scheduler's. What is being compared is which processes started and how
/// many of each.
fn programs(started: &[String]) -> Vec<String> {
    let mut programs: Vec<String> = started
        .iter()
        .map(|argv| {
            argv.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    programs.sort();
    programs
}

/// Returns once the clock has moved into a later second than the one it was
/// called in.
///
/// A wait on a state and not a wall: nothing is asserted about how long it
/// takes, and what it guarantees is that a record stamped afterwards differs
/// from one stamped before.
fn the_second_turns() {
    let second = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    let called = second();
    while second() == called {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Five worktrees, five identities, counted: the three halves of the criterion
/// at one level.
///
/// Phase 0 of the architecture review of 2026-09-15, which assumed that agents
/// on one machine contend over one `.ank/` and one index, and that a claim needs
/// the network to reach another agent. §7 asserts otherwise, and this measures
/// it through the binary rather than reading it.
///
/// **Counted, never timed** (ADR-cc65f1388a71), with `GIT_TRACE` at an absolute
/// path. At level 1 the count includes the processes git starts on the far
/// side of `file://` -- `upload-pack`, `receive-pack` and what they run --
/// because they inherit the trace and they are processes the verb caused.
fn the_plane_under_concurrency(level: Level) {
    let one = Plane::new(level, 1);
    let five = Plane::new(level, 5);

    // Every worktree has opened its own index under its own identity, which is
    // the state five agents working side by side are in. A cold index pays for
    // its construction once, and that cost belongs to whatever ran first.
    for plane in [&one, &five] {
        for tree in 0..plane.trees.len() {
            let out = plane.ank(tree, &["status", "--json"]);
            assert_eq!(
                out.status.code(),
                Some(0),
                "status in tree {tree}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    // (3) The git process count of each verb is the same with five worktrees as
    // with one. Measured in the main worktree of both, by the same identity,
    // over the same corpus in the same state.
    let held = id(0);
    for verb in [
        &["claim", held.as_str()][..],
        &["status"][..],
        &["context"][..],
    ] {
        if verb[0] == "context" {
            // `context` under a claim renews it, and a record is written to the
            // second: renewed inside the second both claims were taken, it is
            // the same blob, already on origin, and the push sends no pack --
            // four processes fewer at level 1, and which of the two fixtures
            // landed there was the scheduler's call. Measured failing that way
            // in two runs of ten. Both renewals are made to change the record,
            // which is the renewal an agent's work actually performs.
            the_second_turns();
        }
        let (alone, _) = one.corpus.git_processes_at(&one.trees[0], &agent(0), verb);
        let (among, _) = five
            .corpus
            .git_processes_at(&five.trees[0], &agent(0), verb);
        eprintln!(
            "level {level:?}: ank {verb:?} started {} git process(es) with one worktree, {} with five",
            alone.len(),
            among.len()
        );
        assert_eq!(
            programs(&alone),
            programs(&among),
            "level {level:?}: ank {verb:?} starts different git with five worktrees than with one\n\
             one: {alone:#?}\nfive: {among:#?}"
        );
        // The level is a fact of the fixture and not an assumption: a level 1
        // plane whose claim never reached the network would make every count
        // above a level 0 count twice.
        if verb[0] == "claim" {
            let networked = among
                .iter()
                .any(|a| a.starts_with("push ") || a.starts_with("ls-remote "));
            assert_eq!(
                networked,
                level == Level::One,
                "level {level:?}: the claim's network use: {among:#?}"
            );
        }
    }

    // (2) A claim taken in worktree A is what `status` reports in worktree B:
    // with no push at level 0, where there is nothing to push to, and after the
    // push at level 1, which `claim` performed itself.
    match level {
        Level::Zero => assert_eq!(five.corpus.git(&["remote"]), "", "level 0 has no remote"),
        Level::One => assert!(
            five.on_origin(&held).is_some(),
            "level 1: the claim taken in tree 0 is on origin"
        ),
    }
    let out = five.ank(1, &["status", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc = String::from_utf8_lossy(&out.stdout).to_string();
    let elsewhere = doc
        .split_once("\"elsewhere\":[")
        .map(|(_, rest)| rest)
        .unwrap_or_else(|| panic!("status names what other agents hold: {doc}"));
    assert!(
        elsewhere.contains(&format!(
            "\"id\":\"{held}\",\"title\":\"Example task\",\"holder\":\"{}\"",
            agent(0)
        )),
        "level {level:?}: tree 1 does not see the claim tree 0 took: {doc}"
    );

    // (1) Five claims of one task, one per worktree and issued together: one
    // winner and four refusals at code 4. Tree 0's identity hands its task back
    // first, since an identity already holding a claim is refused for being
    // busy, which is another answer to another question.
    let out = five.ank(
        0,
        &[
            "release",
            "--reason",
            "the race below needs this identity free",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let contested = id(1);
    let gate = Barrier::new(five.trees.len());
    let outs: Vec<Output> = std::thread::scope(|s| {
        let racers: Vec<_> = (0..five.trees.len())
            .map(|tree| {
                let (gate, five, contested) = (&gate, &five, &contested);
                s.spawn(move || {
                    gate.wait();
                    five.ank(tree, &["claim", contested])
                })
            })
            .collect();
        racers.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let transcript = || {
        outs.iter()
            .enumerate()
            .map(|(tree, o)| {
                format!(
                    "tree {tree}: {:?} {}{}",
                    o.status.code(),
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut codes: Vec<Option<i32>> = outs.iter().map(|o| o.status.code()).collect();
    codes.sort();
    assert_eq!(
        codes,
        [Some(0), Some(4), Some(4), Some(4), Some(4)],
        "level {level:?}: five concurrent claims\n{}",
        transcript()
    );
    let winner = outs
        .iter()
        .position(|o| o.status.code() == Some(0))
        .unwrap();
    for (tree, out) in outs.iter().enumerate().filter(|(t, _)| *t != winner) {
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(&format!("held by {}", agent(winner))),
            "level {level:?}: tree {tree} is refused naming the winner\n{}",
            transcript()
        );
    }
    let local = five
        .corpus
        .git(&["rev-parse", &format!("refs/ank/claims/{contested}")]);
    let record = five.corpus.git(&["cat-file", "-p", &local]);
    assert!(
        record.contains(&format!("holder: {}", agent(winner))),
        "level {level:?}: the ref every worktree shares names the winner: {record}"
    );
    if level == Level::One {
        assert_eq!(
            five.on_origin(&contested).as_deref(),
            Some(local.as_str()),
            "level 1: origin carries the winner's record and no other"
        );
    }
}

#[test]
fn five_worktrees_under_five_identities_are_arbitrated_and_counted_at_level_0() {
    the_plane_under_concurrency(Level::Zero);
}

#[test]
fn five_worktrees_under_five_identities_are_arbitrated_and_counted_at_level_1_over_file() {
    the_plane_under_concurrency(Level::One);
}

/// A corpus whose first task was claimed and closed through the binary, so
/// that `done` moved its entries into `.ank/archive/entities/`, and the close
/// committed: the state every corpus that has closed one task is in
/// (ADR-302efb9c5e40).
fn with_a_committed_archive() -> Corpus {
    let c = Corpus::new();
    let head = c.git(&["rev-parse", "HEAD"]);
    let task = id(0);
    for args in [
        vec!["claim", task.as_str()],
        vec!["log", task.as_str(), "a first note"],
        vec!["log", task.as_str(), "a second note"],
        vec!["done", "--proof", &format!("commit:{head}")],
    ] {
        let out = c.ank(&args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "ank {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    c.git(&["add", "-A"]);
    c.git(&["commit", "-qm", "close"]);
    c
}

/// The archived files, relative to the repository, in name order.
fn archived_files(c: &Corpus) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(c.0.join(".ank/archive/entities"))
        .expect("done archives the entries of the task it ends")
        .map(|e| e.unwrap().path())
        .collect();
    found.sort();
    found
}

/// `check` judges the archive against HEAD in the processes it already starts
/// (TASK-1a180fbf2009).
///
/// HEAD's tree of the archive directory used to be one `cat-file -p` of its
/// own, and the archived files one `hash-object --stdin-paths` beside the one
/// that hashes the hot corpus, both after a `rev-parse --verify HEAD^{commit}`
/// asked only to learn whether HEAD resolves: 19 processes on this fixture at
/// 53a7db54, and 16 once the tree travels in the `cat-file --batch` that reads
/// the default branch, where an unborn HEAD is a path reported missing, and the
/// archived paths in the hot ones' `hash-object`.
#[test]
fn check_judges_the_archive_against_head_in_the_processes_it_already_starts() {
    let c = with_a_committed_archive();
    assert!(
        archived_files(&c).len() >= 3,
        "the fixture archives the task's entries"
    );
    c.json(&["check", "--json"]);
    let (started, _) = c.git_processes(&["check", "--json"]);
    let count = |p: &dyn Fn(&str) -> bool| started.iter().filter(|a| p(a)).count();
    assert_eq!(
        count(&|a| a.starts_with("cat-file -p HEAD:")),
        0,
        "HEAD's archive tree is read in the batch already open: {started:#?}"
    );
    assert_eq!(
        count(&|a| a == "hash-object --stdin-paths"),
        1,
        "the archived paths are hashed with the hot ones: {started:#?}"
    );
    assert_eq!(
        count(&|a| a.starts_with("rev-parse --verify --quiet 'HEAD^{commit}'")),
        0,
        "whether HEAD resolves is the batch's answer: {started:#?}"
    );
    // 14 warm: the version and the directories are kept in
    // `<git dir>/ank/git-cache` (TASK-032a158c2010). 11: `refs/ank/`, `HEAD`
    // and the default branch's tip read from the ref files (TASK-b0f279b3de88).
    assert_eq!(started.len(), 11, "check: the git processes {started:#?}");
}

/// An archived file altered and another deleted in the work tree are judged as
/// they were before the archive travelled in the batches (TASK-1a180fbf2009),
/// on the default branch, with a default branch that names no commit, and on
/// an unborn HEAD: the two states where HEAD's tree used to be asked after a
/// `rev-parse` of its own, and is now a path the batch reports missing or is
/// asked on its own. Each stdout is a literal measured on 53a7db54, the
/// altered file's name aside, which is an identifier minted per run.
#[test]
fn an_archived_file_altered_and_one_deleted_are_the_findings_they_were() {
    let c = with_a_committed_archive();
    // Once, so the closed task's claim ref is pruned and what follows reads
    // one plane.
    c.json(&["check", "--json"]);
    let files = archived_files(&c);
    let name = files[0].file_name().unwrap().to_string_lossy().to_string();
    let mut altered = std::fs::read_to_string(&files[0]).unwrap();
    altered.push_str("edited after the close\n");
    std::fs::write(&files[0], altered).unwrap();
    std::fs::remove_file(&files[1]).unwrap();
    let check = |c: &Corpus| {
        c.json(&["check", "--json"])
            .replace(&name, "<altered>")
            .trim_end()
            .to_string()
    };
    let changed = r#"{"level":"fault","kind":"archive-changed","subject":"archive/entities/<altered>","message":"archived file changed: its bytes no longer match the blob HEAD holds, and an archived entity is never edited (git checkout -- .ank/archive/entities/<altered> restores it)","note":[],"charge":[],"owed":true}"#;
    let unattested = r#"{"level":"signal","kind":"unattested-proof","subject":"TASK-100000000000","message":"done with no test proof: nothing external anchors it (ank attest TASK-100000000000 --proof test:<run-id> --detached)","note":[],"charge":[],"owed":true}"#;
    let authorless = r#"{"level":"signal","kind":"authorless","subject":"corpus","message":"8 entities predate the author field: the burst and self-blocking signals skip them","note":[],"charge":[],"owed":false}"#;
    let signers = r#"{"level":"signal","kind":"no-signers","subject":"signers","message":"no ratification key declared: permissions are advisory, not enforced (§8)","note":[],"charge":[],"owed":false}"#;
    let uncompared = r#"{"level":"signal","kind":"drift-uncompared","subject":"corpus","message":"nosuch names no commit here, so this corpus was not compared against the default branch (git fetch origin nosuch)","note":[],"charge":[],"owed":true}"#;
    let head = r#"{"contract":1,"faults":1,"signals":3,"unowed":2,"tasks":8,"adr":0,"hot_files":8,"plane_bytes":0,"pruned":[],"findings":["#;

    assert_eq!(
        check(&c),
        format!("{head}{changed},{unattested},{authorless},{signers}]}}"),
        "on the default branch"
    );

    let config = c.0.join(".ank/config.yml");
    let main = std::fs::read_to_string(&config).unwrap();
    std::fs::write(
        &config,
        main.replace("default_branch: main", "default_branch: nosuch"),
    )
    .unwrap();
    assert_eq!(
        check(&c),
        format!("{head}{changed},{authorless},{uncompared},{signers}]}}"),
        "with a default branch that names no commit"
    );
    std::fs::write(&config, &main).unwrap();

    c.git(&["symbolic-ref", "HEAD", "refs/heads/unborn"]);
    // HEAD carries no tree, so only the index answers for the archive.
    let by_index = changed.replace("the blob HEAD holds", "the digest the index holds");
    assert_eq!(
        check(&c),
        format!("{head}{by_index},{unattested},{authorless},{signers}]}}"),
        "on an unborn HEAD"
    );
}
