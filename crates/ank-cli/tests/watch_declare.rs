//! `ank init` and `ank watch` declare the checkout they run in, and a running
//! watcher re-reads `watch.yml` (ADR-f6b8e6539335), driven through the binary.
//!
//! **Every process here runs with `ANK_WATCH_DECLARE` removed**, because the
//! repository's `.cargo/config.toml` sets it to `off` for the whole suite: the
//! hundreds of `ank init` the other files run must never reach a reader's real
//! `watch.yml`. The first test measures that the setting reaches this process,
//! so a suite that stopped inheriting it fails here rather than in somebody's
//! home directory.

use crate::index_file;
use crate::scratch;
use ank_contract::env::ANK_WATCH_DECLARE;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

fn ank_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ank"))
}

/// A reader's configuration home, both platform rules pointed at it.
struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let dir = scratch::dir("declare-home");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gitconfig"), "[commit]\n\tgpgsign = false\n").unwrap();
        Home(dir)
    }

    fn watch_file(&self) -> PathBuf {
        self.0.join("ank").join("watch.yml")
    }

    fn watch_text(&self) -> String {
        std::fs::read_to_string(self.watch_file()).unwrap_or_default()
    }

    /// The environment of a reader who has not opted out.
    fn apply(&self, cmd: &mut Command) {
        let config = self.0.join("gitconfig");
        cmd.env("GIT_CONFIG_GLOBAL", &config)
            .env("GIT_CONFIG_SYSTEM", &config)
            .env("XDG_CONFIG_HOME", &self.0)
            .env("APPDATA", &self.0)
            .env("HOME", &self.0)
            .env("ANK_AGENT", "test@ank.local")
            .env_remove(ANK_WATCH_DECLARE);
    }

    fn ank(&self, cwd: &Path, args: &[&str]) -> Output {
        let mut c = Command::new(ank_bin());
        c.args(args).current_dir(cwd);
        self.apply(&mut c);
        c.output().expect("ank must have been built")
    }

    fn git(&self, cwd: &Path, args: &[&str]) {
        let mut c = Command::new("git");
        c.args(args).current_dir(cwd);
        self.apply(&mut c);
        let out = c.output().expect("git is a hard dependency");
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    /// A repository with one commit and no corpus yet.
    ///
    /// Its identity is its root commit, so `what` goes into the message: two
    /// repositories with the same tree, author and message committed in the
    /// same second share one hash, and the declaration then sees one checkout
    /// identity with two paths.
    fn repository(&self, what: &str) -> PathBuf {
        let root = scratch::dir(what).join("tree");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        self.git(&root, &["init", "-q", "-b", "main"]);
        self.git(&root, &["config", "user.email", "test@ank.local"]);
        self.git(&root, &["config", "user.name", "Test"]);
        self.git(&root, &["config", "gc.auto", "0"]);
        self.git(&root, &["config", "maintenance.auto", "false"]);
        self.git(&root, &["add", "-A"]);
        self.git(&root, &["commit", "-qm", &format!("first {what}")]);
        root
    }

    /// A repository carrying a corpus, initialised with the declaration off so
    /// that whatever declares it later is what the test is about.
    fn undeclared_corpus(&self, what: &str) -> PathBuf {
        let root = self.repository(what);
        let mut c = Command::new(ank_bin());
        c.arg("init").current_dir(&root);
        self.apply(&mut c);
        c.env(ANK_WATCH_DECLARE, "off");
        let out = c.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(!self.watch_file().exists(), "off wrote a declaration");
        root
    }

    fn identity(&self, root: &Path) -> String {
        let out = Command::new("git")
            .args(["rev-list", "--max-parents=0", "HEAD"])
            .current_dir(root)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}

fn index(root: &Path) -> PathBuf {
    index_file::path(&root.join(".ank"))
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!("timed out waiting for {what}");
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Measured rather than assumed: the opt-out the rest of the suite relies on
/// reaches the test process, and so every `ank` it spawns.
#[test]
fn the_suite_runs_with_the_declaration_off() {
    assert_eq!(
        std::env::var(ANK_WATCH_DECLARE).as_deref(),
        Ok("off"),
        ".cargo/config.toml no longer reaches the suite, and every ank init in it \
         would write into the real reader's watch.yml"
    );
}

#[test]
fn init_declares_a_repository_with_a_commit_and_creates_watch_yml() {
    let home = Home::new();
    let root = home.repository("init-declares");
    let out = home.ank(&root, &["init"]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("so ank watch keeps it warm"), "{said}");

    let listed = home.ank(&scratch::dir("elsewhere"), &["watch", "--list"]);
    assert!(listed.status.success(), "{listed:?}");
    let text = String::from_utf8_lossy(&listed.stdout);
    assert!(text.contains(&home.identity(&root)), "{text}");
    assert!(text.contains("watching 1 corpus, 1 checkout"), "{text}");

    // Again, and nothing is added twice.
    let before = home.watch_text();
    let out = home.ank(&root, &["init"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(home.watch_text(), before);
}

#[test]
fn init_with_no_commit_declares_nothing_and_still_succeeds() {
    let home = Home::new();
    let root = scratch::dir("no-commit").join("tree");
    std::fs::create_dir_all(&root).unwrap();
    home.git(&root, &["init", "-q", "-b", "main"]);
    let out = home.ank(&root, &["init"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("no commit yet"), "{said}");
    assert!(!home.watch_file().exists());
}

#[test]
fn init_with_nowhere_to_declare_still_succeeds_and_says_so() {
    let home = Home::new();
    let root = home.repository("no-home");
    let mut c = Command::new(ank_bin());
    c.arg("init").current_dir(&root);
    home.apply(&mut c);
    c.env_remove("APPDATA")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("HOME");
    let out = c.output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("not declared for ank watch"), "{said}");
}

#[test]
fn off_declares_nothing_from_init_or_from_watch() {
    let home = Home::new();
    let root = home.undeclared_corpus("off");
    let mut c = Command::new(ank_bin());
    c.args(["watch", "--once"]).current_dir(&root);
    home.apply(&mut c);
    c.env(ANK_WATCH_DECLARE, "off");
    let out = c.output().unwrap();
    assert_eq!(out.status.code(), Some(9), "{out:?}");
    assert!(!home.watch_file().exists());
}

#[test]
fn watch_started_in_an_undeclared_checkout_declares_it_and_warms_it() {
    let home = Home::new();
    let other = home.undeclared_corpus("other");
    let root = home.undeclared_corpus("started-here");
    // A declaration the reader wrote, with a comment of theirs.
    std::fs::create_dir_all(home.watch_file().parent().unwrap()).unwrap();
    let mine = format!(
        "# mine, keep this\nschema: 1\nwatch:\n  {}: {}\n",
        home.identity(&other),
        other.display()
    );
    std::fs::write(home.watch_file(), &mine).unwrap();
    index_file::remove_all(&root.join(".ank"));

    // From a subdirectory: the walk up every verb performs finds the checkout.
    let out = home.ank(&root.join("src"), &["watch", "--once"]);
    assert!(out.status.success(), "{out:?}");
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(
        log.contains(&format!("declared {}", home.identity(&root))),
        "{log}"
    );
    assert!(
        index(&root).is_file(),
        "the checkout it declared was not warmed"
    );

    let text = home.watch_text();
    assert!(
        text.starts_with(&mine),
        "the reader's file was not kept:\n{text}"
    );
    let listed = home.ank(&scratch::dir("elsewhere"), &["watch", "--list"]);
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains("watching 2 corpora, 2 checkouts"),
        "{listed}"
    );
}

#[test]
fn watch_list_in_an_undeclared_checkout_writes_nothing() {
    let home = Home::new();
    let root = home.undeclared_corpus("list-only");
    let out = home.ank(&root, &["watch", "--list"]);
    assert_eq!(out.status.code(), Some(9), "{out:?}");
    assert!(!home.watch_file().exists());
}

#[test]
fn a_corpus_declared_while_the_watcher_runs_is_warmed_without_a_restart() {
    let home = Home::new();
    let first = home.undeclared_corpus("running-first");
    let second = home.undeclared_corpus("running-second");
    std::fs::create_dir_all(home.watch_file().parent().unwrap()).unwrap();
    std::fs::write(
        home.watch_file(),
        format!(
            "schema: 1\nwatch:\n  {}: {}\n",
            home.identity(&first),
            first.display()
        ),
    )
    .unwrap();
    index_file::remove_all(&first.join(".ank"));
    index_file::remove_all(&second.join(".ank"));

    let mut c = Command::new(ank_bin());
    c.args(["watch", "--interval", "50"])
        .current_dir(scratch::dir("outside"))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    home.apply(&mut c);
    let _running = Running(c.spawn().unwrap());
    until("the declared corpus to be warmed", || {
        index(&first).is_file()
    });
    assert!(!index(&second).exists(), "an undeclared corpus was read");

    // Declared by init, the way a reader adds one, while the watcher runs.
    let out = home.ank(&second, &["init"]);
    assert!(out.status.success(), "{out:?}");
    until("the corpus declared after start to be warmed", || {
        index(&second).is_file()
    });
}

/// The three ways an entry of `watch.yml` stops resolving (ADR-b98049498b56),
/// each with the words the watcher names it in.
#[derive(Clone, Copy, Debug)]
enum Dead {
    /// The checkout was deleted from disk.
    Gone,
    /// The directory is a repository again, with no `.ank/`.
    NoCorpus,
    /// The directory carries a corpus, but of another repository than its key.
    Rerooted,
}

impl Dead {
    const ALL: [Dead; 3] = [Dead::Gone, Dead::NoCorpus, Dead::Rerooted];

    fn why(self) -> &'static str {
        match self {
            Dead::Gone => "does not exist",
            Dead::NoCorpus => "carries no .ank/",
            Dead::Rerooted => "is repository",
        }
    }

    /// Makes the checkout at `root`, declared under its identity, stop
    /// resolving in this way.
    fn kill(self, home: &Home, root: &Path) {
        std::fs::remove_dir_all(root).unwrap();
        match self {
            Dead::Gone => {}
            Dead::NoCorpus | Dead::Rerooted => {
                std::fs::create_dir_all(root).unwrap();
                std::fs::write(root.join("file"), format!("{self:?}\n")).unwrap();
                home.git(root, &["init", "-q", "-b", "main"]);
                home.git(root, &["config", "user.email", "test@ank.local"]);
                home.git(root, &["config", "user.name", "Test"]);
                home.git(root, &["add", "-A"]);
                home.git(root, &["commit", "-qm", &format!("again {self:?}")]);
                if let Dead::Rerooted = self {
                    let mut c = Command::new(ank_bin());
                    c.arg("init").current_dir(root);
                    home.apply(&mut c);
                    c.env(ANK_WATCH_DECLARE, "off");
                    let out = c.output().unwrap();
                    assert!(out.status.success(), "{out:?}");
                }
            }
        }
    }
}

/// `watch.yml` declaring `roots` under their own identities, in this order,
/// written by the reader and so never touched by the watcher afterwards.
fn declare_all(home: &Home, roots: &[&Path]) -> String {
    let mut text = String::from("# the reader's own\nschema: 1\nwatch:\n");
    for root in roots {
        text.push_str(&format!("  {}: {}\n", home.identity(root), root.display()));
    }
    std::fs::create_dir_all(home.watch_file().parent().unwrap()).unwrap();
    std::fs::write(home.watch_file(), &text).unwrap();
    text
}

/// The watcher's own line about the dead entry: its path, and why.
fn names_the_dead(log: &str, root: &Path, dead: Dead) -> bool {
    log.lines()
        .any(|l| l.contains(&root.display().to_string()) && l.contains(dead.why()))
}

#[test]
fn an_entry_that_no_longer_resolves_is_skipped_and_named_and_once_watches_the_rest() {
    for dead in Dead::ALL {
        let home = Home::new();
        let first = home.undeclared_corpus(&format!("once-first-{dead:?}"));
        let second = home.undeclared_corpus(&format!("once-second-{dead:?}"));
        let third = home.undeclared_corpus(&format!("once-third-{dead:?}"));
        let declared = declare_all(&home, &[&first, &second, &third]);
        let all = home.ank(&scratch::dir("outside"), &["watch", "--once"]);
        assert!(all.status.success(), "{all:?}");

        dead.kill(&home, &second);
        index_file::remove_all(&first.join(".ank"));
        index_file::remove_all(&third.join(".ank"));
        let out = home.ank(&scratch::dir("outside"), &["watch", "--once"]);
        assert_eq!(
            out.status.code(),
            all.status.code(),
            "{dead:?}: --once exits as it does when all resolve: {out:?}"
        );
        let log = String::from_utf8_lossy(&out.stderr);
        assert!(names_the_dead(&log, &second, dead), "{dead:?}: {log}");
        assert!(index(&first).is_file(), "{dead:?}: first not warmed: {log}");
        assert!(index(&third).is_file(), "{dead:?}: third not warmed: {log}");
        assert_eq!(home.watch_text(), declared, "{dead:?}: watch.yml moved");

        // The listing says the same thing, and counts what is watched.
        let listed = home.ank(&scratch::dir("outside"), &["watch", "--list"]);
        assert!(listed.status.success(), "{dead:?}: {listed:?}");
        let text = String::from_utf8_lossy(&listed.stdout);
        assert!(names_the_dead(&text, &second, dead), "{dead:?}: {text}");
        assert!(
            text.contains("watching 2 corpora, 2 checkouts"),
            "{dead:?}: {text}"
        );
        assert_eq!(home.watch_text(), declared, "{dead:?}: watch.yml moved");
    }
}

#[test]
fn a_running_watcher_picks_up_a_fourth_checkout_while_the_second_is_dead() {
    for dead in Dead::ALL {
        let home = Home::new();
        let first = home.undeclared_corpus(&format!("run-first-{dead:?}"));
        let second = home.undeclared_corpus(&format!("run-second-{dead:?}"));
        let third = home.undeclared_corpus(&format!("run-third-{dead:?}"));
        let fourth = home.undeclared_corpus(&format!("run-fourth-{dead:?}"));
        let declared = declare_all(&home, &[&first, &second, &third]);
        dead.kill(&home, &second);
        for root in [&first, &third, &fourth] {
            index_file::remove_all(&root.join(".ank"));
        }

        let log_file = scratch::dir(&format!("run-log-{dead:?}")).join("watch.log");
        std::fs::create_dir_all(log_file.parent().unwrap()).unwrap();
        let mut c = Command::new(ank_bin());
        c.args(["watch", "--interval", "50"])
            .current_dir(scratch::dir("outside"))
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log_file).unwrap());
        home.apply(&mut c);
        let mut running = Running(c.spawn().unwrap());
        let log = || std::fs::read_to_string(&log_file).unwrap_or_default();
        until("the live entries to be warmed", || {
            // A watcher that refused to start is a failure now, not after the
            // deadline.
            if let Some(status) = running.0.try_wait().unwrap() {
                panic!("{dead:?}: the watcher exited {status}: {}", log());
            }
            index(&first).is_file() && index(&third).is_file()
        });
        assert!(names_the_dead(&log(), &second, dead), "{dead:?}: {}", log());
        assert!(!index(&fourth).exists(), "an undeclared corpus was read");

        // The reader appends the fourth by hand, the second still dead.
        let mut grown = declared.clone();
        grown.push_str(&format!(
            "  {}: {}\n",
            home.identity(&fourth),
            fourth.display()
        ));
        std::fs::write(home.watch_file(), &grown).unwrap();
        until("the fourth checkout to be warmed at the re-read", || {
            index(&fourth).is_file()
        });
        // Named again at the re-read, and the file still the reader's.
        until("the dead entry to be named at the re-read", || {
            log()
                .lines()
                .filter(|l| l.contains(&second.display().to_string()) && l.contains(dead.why()))
                .count()
                >= 2
        });
        assert_eq!(home.watch_text(), grown, "{dead:?}: watch.yml moved");
    }
}

#[test]
fn a_watch_yml_that_does_not_parse_is_still_refused_whole() {
    let home = Home::new();
    let first = home.undeclared_corpus("unparsed-first");
    std::fs::create_dir_all(home.watch_file().parent().unwrap()).unwrap();
    let broken = format!(
        "schema: 1\nwatch:\n  {}: [{}\n",
        home.identity(&first),
        first.display()
    );
    std::fs::write(home.watch_file(), &broken).unwrap();
    for flag in ["--once", "--list"] {
        let out = home.ank(&scratch::dir("outside"), &["watch", flag]);
        assert_eq!(out.status.code(), Some(9), "{flag}: {out:?}");
        assert!(
            !index(&first).exists(),
            "{flag}: a refused file was watched"
        );
        assert_eq!(home.watch_text(), broken);
    }
}

/// `ank init` in `root`, held by the declaration gate in `gate`, its output
/// going to files beside the markers so a red names what the process said.
fn gated_init(home: &Home, root: &Path, gate: &Path, name: &str) -> Running {
    let mut c = Command::new(ank_bin());
    c.arg("init")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(gate.join(format!("{name}.out"))).unwrap())
        .stderr(std::fs::File::create(gate.join(format!("{name}.err"))).unwrap());
    home.apply(&mut c);
    c.env(ank_contract::env::ANK_WATCH_DECLARE_GATE, gate)
        .env_remove(ank_contract::env::ANK_GUARD_EDIT)
        .env_remove(ank_contract::env::ANK_GUARD_CORPUS);
    Running(c.spawn().expect("ank must have been built"))
}

/// Whether process `pid` has left the marker `what` at the gate.
fn at(gate: &Path, pid: u32, what: &str) -> bool {
    gate.join(format!("{pid}.{what}")).exists()
}

/// Waits for `count` to reach `target` for as long as it keeps moving, and
/// fails once it has stood still for a whole stall: a slow runner is waited
/// for, a wedged one is reported where it stopped.
fn progressing(what: &str, target: usize, mut count: impl FnMut() -> usize) {
    const STALL: Duration = Duration::from_secs(30);
    let mut seen = count();
    let mut moved = Instant::now();
    while seen < target {
        std::thread::sleep(Duration::from_millis(10));
        let now = count();
        if now != seen {
            seen = now;
            moved = Instant::now();
        } else if moved.elapsed() > STALL {
            panic!("{what}: stopped at {seen} of {target}");
        }
    }
}

/// Several `ank init` against one `watch.yml` at the same moment, and every
/// checkout is declared afterwards (TASK-18280642110f, issue #876).
///
/// **Arranged, never retried.** Every init is held at the gate the moment it
/// has read the file, and none is let go before every one of them has reached
/// the declaration -- either inside its read-edit-rename window or waiting for
/// the one that is. Without a lock all of them are inside at once, each holding
/// the same file, and the writes that follow erase each other: the red this
/// test was written against lost all but one declaration on every run.
#[test]
fn inits_declaring_at_the_same_moment_are_all_kept() {
    const CHECKOUTS: usize = 4;
    let home = Home::new();
    let roots: Vec<PathBuf> = (0..CHECKOUTS)
        .map(|i| home.repository(&format!("same-moment-{i}")))
        .collect();
    let gate = scratch::dir("declare-gate");
    std::fs::create_dir_all(&gate).unwrap();
    let mut running: Vec<Running> = roots
        .iter()
        .enumerate()
        .map(|(i, r)| gated_init(&home, r, &gate, &format!("init-{i}")))
        .collect();
    let pids: Vec<u32> = running.iter().map(|r| r.0.id()).collect();

    progressing("every init to reach the declaration", CHECKOUTS, || {
        pids.iter()
            .filter(|&&p| at(&gate, p, "read") || at(&gate, p, "blocked"))
            .count()
    });
    let inside = pids.iter().filter(|&&p| at(&gate, p, "read")).count();
    eprintln!(
        "arranged: {inside} inside the window, {} waiting for it",
        CHECKOUTS - inside
    );

    // Let each go once it is inside, one at a time or all at once, as the
    // implementation admits them, until every one has exited.
    let mut status = [None; CHECKOUTS];
    progressing("every init to finish", CHECKOUTS, || {
        for (i, r) in running.iter_mut().enumerate() {
            if at(&gate, pids[i], "read") && !at(&gate, pids[i], "go") {
                std::fs::write(gate.join(format!("{}.go", pids[i])), "").unwrap();
            }
            if status[i].is_none() {
                status[i] = r.0.try_wait().unwrap();
            }
        }
        status.iter().filter(|s| s.is_some()).count()
    });
    for (i, s) in status.iter().enumerate() {
        let said = std::fs::read_to_string(gate.join(format!("init-{i}.err"))).unwrap();
        assert!(s.unwrap().success(), "init-{i}: {s:?} {said}");
    }

    let text = home.watch_text();
    let missing: Vec<String> = roots
        .iter()
        .filter(|r| !text.contains(&home.identity(r)))
        .map(|r| r.display().to_string())
        .collect();
    assert!(
        missing.is_empty(),
        "{} of {CHECKOUTS} declarations lost with {inside} inside the window at once: \
         {missing:?}\n{text}",
        missing.len()
    );
    let listed = home.ank(&scratch::dir("same-moment-list"), &["watch", "--list"]);
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains(&format!(
            "watching {CHECKOUTS} corpora, {CHECKOUTS} checkouts"
        )),
        "{listed}"
    );
}

/// An init killed while it holds the declaration leaves it to the next one:
/// the lock dies with its holder, and the file is the one it found.
#[test]
fn an_init_killed_inside_the_declaration_does_not_hold_up_the_next() {
    let home = Home::new();
    let killed = home.repository("killed-inside");
    let next = home.repository("after-the-kill");
    let gate = scratch::dir("declare-gate-kill");
    std::fs::create_dir_all(&gate).unwrap();

    let mut first = gated_init(&home, &killed, &gate, "killed");
    let first_pid = first.0.id();
    progressing("the first init to be inside the window", 1, || {
        usize::from(at(&gate, first_pid, "read"))
    });
    let mut second = gated_init(&home, &next, &gate, "next");
    let second_pid = second.0.id();
    progressing("the second init to wait for the first", 1, || {
        usize::from(at(&gate, second_pid, "blocked"))
    });
    assert!(
        !at(&gate, second_pid, "read"),
        "the second init read the file while the first held it"
    );

    // Killed while it holds the declaration and has written nothing back.
    first.0.kill().unwrap();
    first.0.wait().unwrap();
    progressing("the second init to take the declaration", 1, || {
        usize::from(at(&gate, second_pid, "read"))
    });
    std::fs::write(gate.join(format!("{second_pid}.go")), "").unwrap();
    let mut done = None;
    progressing("the second init to finish", 1, || {
        done = second.0.try_wait().unwrap();
        usize::from(done.is_some())
    });
    assert!(done.unwrap().success(), "{done:?}");

    let text = home.watch_text();
    assert!(text.contains(&home.identity(&next)), "{text}");
    assert!(!text.contains(&home.identity(&killed)), "{text}");
}
