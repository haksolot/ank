//! The watcher mirrors claims from the remote that carries them
//! (ADR-b6fe84504ff2, TASK-451aaa32043f).
//!
//! Through the binary, over bare remotes reached by `file://`, and counted with
//! `GIT_TRACE2_EVENT` at an absolute path (ADR-cc65f1388a71): one `start` per
//! process, written by git itself. Only the processes a non-git parent started
//! are counted -- a trace2 session id with no `/` -- so the `upload-pack` a
//! fetch over `file://` starts, and whatever git runs on its own behalf, are
//! left out: they are git's work and not the watcher's.
//!
//! The origin-only literal is what the binary before this change ran
//! (2b7c8957), measured in the same layout: the identity at startup, then a
//! cycle of `config`, `fetch`, `for-each-ref`, then the warming's own four.

use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");
const T: &str = "TASK-000000000001";
const FIRST: &str = "first@ank.local";
const SECOND: &str = "second@ank.local";

fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("watch-remote-gitconfig");
        fs::write(
            &p,
            "[commit]\n\tgpgsign = false\n[user]\n\tname = t\n\temail = t@example.com\n\
             [gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n[core]\n\tautocrlf = false\n\
             [protocol \"file\"]\n\tallow = always\n",
        )
        .unwrap();
        p
    })
    .as_path()
}

/// A process with the isolated configuration and `home` as the reader's
/// configuration directory, on both platform rules at once.
fn spawn(program: &str, home: &Path) -> Command {
    let mut c = Command::new(program);
    let config = isolated_git_config();
    let root = scratch::root();
    c.env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_SYSTEM", config)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env("HOME", home)
        .env("TMPDIR", root)
        .env("TMP", root)
        .env("TEMP", root);
    c
}

fn run(program: &str, home: &Path, dir: &Path, args: &[&str]) -> String {
    let out = spawn(program, home)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(
        out.status.success(),
        "{program} {args:?} in {}: {}{}",
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// `file:///C:/...` on Windows, `file:///tmp/...` elsewhere.
fn file_url(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

/// The arguments after `git` of every process a non-git parent started.
fn calls(trace: &Path) -> Vec<String> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    text.lines()
        .filter(|l| l.contains("\"event\":\"start\""))
        .filter(|l| {
            let sid = l.split("\"sid\":\"").nth(1).unwrap_or("");
            !sid.split('"').next().unwrap_or("").contains('/')
        })
        .map(|l| {
            let argv = l.split("\"argv\":[").nth(1).unwrap_or("");
            let argv = argv.split("\"]").next().unwrap_or("");
            argv.trim_start_matches('"')
                .split("\",\"")
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ")
                .replace("\\\\", "\\")
        })
        .collect()
}

/// Two clones of one corpus, the second declared to a watcher: `first` claims,
/// `second` is where the claim has to arrive.
struct Layout {
    base: PathBuf,
    home: PathBuf,
    first: PathBuf,
    second: PathBuf,
}

impl Layout {
    /// Bare `origin`, and a bare `ank` beside it when `with_ank`; `first`
    /// claims `T`, which travels wherever the routing of ADR-b6fe84504ff2
    /// sends it, after `second` has run one `status` so that its refspecs are
    /// already what the repair makes them and no later verb fetches.
    fn new(what: &str, with_ank: bool) -> Layout {
        let base = scratch::dir(what);
        let home = base.join("home");
        fs::create_dir_all(home.join("ank")).unwrap();
        let first = base.join("first");
        let second = base.join("second");
        let git = |dir: &Path, args: &[&str]| run("git", &home, dir, args);

        let remotes: &[&str] = if with_ank {
            &["origin", "ank"]
        } else {
            &["origin"]
        };
        for name in remotes {
            let bare = base.join(format!("{name}.git"));
            fs::create_dir_all(&bare).unwrap();
            git(&bare, &["init", "-q", "--bare", "-b", "main"]);
        }

        fs::create_dir_all(first.join(".ank/entities")).unwrap();
        fs::create_dir_all(first.join("src")).unwrap();
        git(&first, &["init", "-q", "-b", "main"]);
        fs::write(
            first.join(".ank/config.yml"),
            "schema: 1\nclaim_ttl_max: 2h\ndefault_branch: main\n",
        )
        .unwrap();
        fs::write(first.join(".gitignore"), ".ank/index.db*\n").unwrap();
        fs::write(first.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(
            first.join(".ank/entities").join(format!("{T}.md")),
            format!(
                "---\nid: {T}\ntype: task\nslug: example\ntitle: The watched task\n\
                 created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - src/**\n\
                 blocked_by: []\ndone_criteria: |\n  A verifiable criterion.\n\
                 criteria_by: creator\nschema: 1\nversion: 1\n---\n\nFree body.\n"
            ),
        )
        .unwrap();
        git(&first, &["add", "-A"]);
        git(&first, &["commit", "-qm", "seed"]);
        for name in remotes {
            let url = file_url(&base.join(format!("{name}.git")));
            git(&first, &["remote", "add", name, &url]);
            git(&first, &["push", "-q", name, "main"]);
        }

        let origin = file_url(&base.join("origin.git"));
        run(
            "git",
            &home,
            &base,
            &["clone", "-q", &origin, second.to_str().unwrap()],
        );
        if with_ank {
            git(
                &second,
                &["remote", "add", "ank", &file_url(&base.join("ank.git"))],
            );
        }
        let layout = Layout {
            base,
            home: home.clone(),
            first,
            second,
        };
        layout.ank(&layout.second, SECOND, &["status"]);
        layout.ank(&layout.first, FIRST, &["claim", T]);
        assert_eq!(
            layout.refs("refs/ank/claims/"),
            "",
            "the second clone holds no claim of its own before the watcher runs"
        );

        let identity = run(
            "git",
            &layout.home,
            &layout.second,
            &["rev-list", "--max-parents=0", "--reverse", "HEAD"],
        );
        fs::write(
            layout.home.join("ank/watch.yml"),
            format!(
                "schema: 1\nfetch: 1\nwatch:\n  {}: {}\n",
                identity.trim(),
                layout.second.display()
            ),
        )
        .unwrap();
        layout
    }

    fn ank(&self, dir: &Path, agent: &str, args: &[&str]) -> String {
        let out = spawn(ANK, &self.home)
            .args(args)
            .arg("--repo")
            .arg(dir)
            .env("ANK_AGENT", agent)
            .current_dir(scratch::root())
            .output()
            .expect("the binary must have been built");
        assert!(
            out.status.success(),
            "ank {args:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    /// The refs of the second clone under `prefix`, one name per line.
    fn refs(&self, prefix: &str) -> String {
        run(
            "git",
            &self.home,
            &self.second,
            &["for-each-ref", "--format=%(refname)", prefix],
        )
    }

    /// One `ank watch --once`, and the git processes it started.
    fn cycle(&self) -> Vec<String> {
        let trace = self.base.join("watch.trace");
        let _ = fs::remove_file(&trace);
        let out = spawn(ANK, &self.home)
            .args(["watch", "--once"])
            .env("ANK_AGENT", SECOND)
            .env("GIT_TRACE2_EVENT", &trace)
            .current_dir(scratch::root())
            .output()
            .expect("the binary must have been built");
        assert!(
            out.status.success(),
            "ank watch --once: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        calls(&trace)
    }
}

/// The warming's own processes, the same in every layout: `ank find` asking
/// git what it always asks. Not the version, which an earlier verb in this
/// checkout left in `<git dir>/ank/git-cache` (TASK-032a158c2010); still the
/// directories, whose key the `config` the setup rewrote has moved since. Not
/// the enumeration of `refs/ank/`, which `find` reads from the ref files
/// (TASK-b0f279b3de88); the cycle's own `for-each-ref` of its mirror is a
/// question git still answers.
const WARM: [&str; 2] = [
    "rev-parse --path-format=absolute --git-dir --git-common-dir --show-toplevel",
    "rev-list --max-parents=0 --reverse HEAD",
];

/// The startup: the identity the declaration is checked against, and the one
/// question this change adds -- which remote carries the claims, asked of the
/// resolver `crates/ank-cli/src/git.rs` routes every verb with, once per
/// checkout and never per cycle.
const STARTUP: [&str; 2] = [
    "rev-list --max-parents=0 --reverse HEAD",
    r"config --get-regexp ^remote\.(origin|ank)\.url$",
];

#[test]
fn with_ank_a_cycle_mirrors_claims_from_ank_and_fetches_nothing_from_origin() {
    let l = Layout::new("watch-remote-ank", true);
    let calls = l.cycle();

    let fetches: Vec<&String> = calls.iter().filter(|c| c.starts_with("fetch ")).collect();
    assert_eq!(
        fetches,
        [
            "fetch --quiet --prune --no-tags --no-write-fetch-head --no-recurse-submodules \
             --refmap= ank +refs/ank/claims/*:refs/ank/watch/ank/claims/*"
        ],
        "one fetch, from ank, into its own mirror: {calls:#?}"
    );
    assert!(
        !calls.iter().any(|c| c.split(' ').any(|a| a == "origin")),
        "the cycle named origin: {calls:#?}"
    );
    let mut expected: Vec<String> = STARTUP.iter().map(|s| s.to_string()).collect();
    expected.extend([
        "config --get remote.ank.url".to_string(),
        fetches[0].clone(),
        "for-each-ref --format=%(refname)%09%(objectname) refs/ank/watch/ank/".to_string(),
    ]);
    expected.extend(WARM.iter().map(|s| s.to_string()));
    assert_eq!(calls, expected);

    assert_eq!(
        l.refs("refs/ank/watch/"),
        format!("refs/ank/watch/ank/claims/{T}\n"),
        "the claim is mirrored under the remote that carries it, and nothing else"
    );
    assert_eq!(l.refs("refs/ank/claims/"), "", "the plane was not touched");

    let status = l.ank(&l.second, SECOND, &["status"]);
    let line = status
        .lines()
        .find(|line| line.contains(T))
        .unwrap_or_else(|| panic!("status lists no claim of {T}:\n{status}"));
    assert!(line.contains(FIRST), "{line}");
}

#[test]
fn without_ank_a_cycle_runs_what_it_ran_before() {
    let l = Layout::new("watch-remote-origin", false);
    let calls = l.cycle();

    // Measured on 2b7c8957, the binary before this change, in this layout.
    let before = [
        "config --get remote.origin.url",
        "fetch --quiet --prune --no-tags --no-write-fetch-head --no-recurse-submodules \
         --refmap= origin +refs/ank/claims/*:refs/ank/watch/origin/claims/*",
        "for-each-ref --format=%(refname)%09%(objectname) refs/ank/watch/origin/",
    ];
    assert_eq!(calls[..STARTUP.len()], STARTUP, "{calls:#?}");
    let cycle: Vec<&str> = calls[STARTUP.len()..].iter().map(String::as_str).collect();
    let mut expected = before.to_vec();
    expected.extend(WARM);
    assert_eq!(cycle, expected, "the cycle moved: {calls:#?}");

    assert_eq!(
        l.refs("refs/ank/watch/"),
        format!("refs/ank/watch/origin/claims/{T}\n")
    );
    let status = l.ank(&l.second, SECOND, &["status"]);
    assert!(
        status
            .lines()
            .any(|line| line.contains(T) && line.contains(FIRST)),
        "{status}"
    );
}

/// What a loopback listener does with a connection: nothing at all, which is a
/// remote that never returns, or a `401` asking for Basic credentials, which is
/// a remote whose fetch would prompt for them (issue #875, TASK-d0f572625502).
#[derive(Clone, Copy)]
enum Answer {
    Nothing,
    Unauthorized,
}

/// A listener on `127.0.0.1` serving `Answer` from a thread of its own.
///
/// **Every connection it holds is closed when it is dropped, on failure too**:
/// a git left behind by a watcher the test had to kill is reading from one of
/// them, and the end of its stream is what ends it.
struct Listener {
    port: u16,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    held: std::sync::Arc<std::sync::Mutex<Vec<std::net::TcpStream>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Listener {
    fn start(answer: Answer) -> Listener {
        use std::io::{Read as _, Write as _};
        use std::sync::atomic::Ordering;
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        socket.set_nonblocking(true).unwrap();
        let port = socket.local_addr().unwrap().port();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (s, h) = (stop.clone(), held.clone());
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::SeqCst) {
                let Ok((mut conn, _)) = socket.accept() else {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                };
                let _ = conn.set_nonblocking(false);
                match answer {
                    Answer::Nothing => h.lock().unwrap().push(conn),
                    Answer::Unauthorized => {
                        let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                        let mut request = Vec::new();
                        let mut buf = [0u8; 4096];
                        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                            match conn.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => request.extend_from_slice(&buf[..n]),
                            }
                        }
                        let _ = conn.write_all(
                            b"HTTP/1.1 401 Unauthorized\r\n\
                              WWW-Authenticate: Basic realm=\"ank\"\r\n\
                              Content-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });
        Listener {
            port,
            stop,
            held,
            thread: Some(thread),
        }
    }
}

impl Listener {
    /// How many of the connections it holds are still open at the other end
    /// once `wait` has passed: whatever a peer sent is read and discarded, and
    /// a connection counts as closed when its stream ends or is reset.
    ///
    /// **Read from the socket, never from a process table**: a git still
    /// connected here is a git still running, whoever its parent was, and on
    /// Windows the one ank's bound killed was Git for Windows' launcher while
    /// the git it had started stayed connected (TASK-44c27a5c7d03, probe run
    /// 50658178922).
    fn still_open_after(&self, wait: std::time::Duration) -> usize {
        use std::io::Read as _;
        let until = std::time::Instant::now() + wait;
        let held: Vec<std::net::TcpStream> = self
            .held
            .lock()
            .unwrap()
            .iter()
            .map(|c| c.try_clone().unwrap())
            .collect();
        held.into_iter()
            .filter(|conn| {
                let mut buf = [0u8; 4096];
                loop {
                    let left = until.saturating_duration_since(std::time::Instant::now());
                    let left = left.max(std::time::Duration::from_millis(1));
                    let _ = conn.set_read_timeout(Some(left));
                    match (&*conn).read(&mut buf) {
                        Ok(0) => break false,
                        Ok(_) => continue,
                        Err(e)
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            if std::time::Instant::now() >= until {
                                break true;
                            }
                        }
                        Err(_) => break false,
                    }
                }
            })
            .count()
    }

    /// How many connections it accepted.
    fn accepted(&self) -> usize {
        self.held.lock().unwrap().len()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        for conn in self.held.lock().unwrap().drain(..) {
            let _ = conn.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// A corpus of its own at `dir`, whose `origin` is `url`, and whose identity --
/// its root commit -- sorts before `before` when one is given.
///
/// The watcher walks its declaration in the order of the identities, so the
/// corpus meant to come first is made to: root commits are written with
/// `commit-tree` until one sorts below the other, which takes two on average.
fn corpus(home: &Path, dir: &Path, url: &str, before: Option<&str>) -> String {
    let git = |args: &[&str]| run("git", home, dir, args);
    fs::create_dir_all(dir.join(".ank/entities")).unwrap();
    git(&["init", "-q", "-b", "main"]);
    fs::write(
        dir.join(".ank/config.yml"),
        "schema: 1\nclaim_ttl_max: 2h\ndefault_branch: main\n",
    )
    .unwrap();
    fs::write(dir.join(".gitignore"), ".ank/index.db*\n").unwrap();
    git(&["add", "-A"]);
    let tree = git(&["write-tree"]);
    let mut n = 0;
    let root = loop {
        let root = git(&["commit-tree", tree.trim(), "-m", &format!("seed {n}")]);
        let root = root.trim().to_string();
        if before.is_none_or(|b| root.as_str() < b) {
            break root;
        }
        n += 1;
    };
    git(&["update-ref", "refs/heads/main", &root]);
    git(&["remote", "add", "origin", url]);
    root
}

/// `ank watch --once` started, and waited for until it exits or `deadline`
/// passes, looking every 20ms. Past the deadline the watcher is killed and the
/// test fails: a run that never ends is the defect, and it must not outlive
/// the test. Answers whether it succeeded, what it will have said, and how
/// long it ran.
///
/// **What it said is a receiver, never a join.** The watcher's standard error
/// ends when the last process holding it does, and on Windows a git the
/// watcher started inherits it: joined here, a git left connected to a remote
/// the test only closes afterwards held the test and the git waiting on each
/// other for two hours (TASK-44c27a5c7d03). The caller reads it with a bound,
/// after asking the remote what is still connected.
fn watch_once_within(
    home: &Path,
    path: Option<&std::ffi::OsStr>,
    deadline: std::time::Duration,
) -> (bool, std::sync::mpsc::Receiver<String>, std::time::Duration) {
    use std::io::Read as _;
    let mut c = spawn(ANK, home);
    if let Some(path) = path {
        c.env("PATH", path);
    }
    let mut child = c
        .args(["watch", "--once"])
        .env("ANK_AGENT", SECOND)
        .current_dir(scratch::root())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("the binary must have been built");
    let mut stderr = child.stderr.take().unwrap();
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        let _ = said.send(text);
    });
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let took = started.elapsed();
    let Some(status) = status else {
        panic!(
            "ank watch --once was killed, still running {}s after it started",
            took.as_secs()
        );
    };
    (status.success(), heard, took)
}

/// A `PATH` whose `git` is a launcher that runs the real git as a child of its
/// own instead of becoming it, as Git for Windows' `bin\\git.exe` and
/// `cmd\\git.exe` do, so that killing the process ank spawned leaves the git
/// doing the work running. On Windows the runner's own `git` already is one
/// (probe run 50658178922, TASK-44c27a5c7d03) and `PATH` is left as it is;
/// elsewhere the launcher is a shell script, and is run once before ank does,
/// because a script written moments before it is executed can meet `ETXTBSY`
/// while another test thread's fork still holds its write descriptor.
fn behind_a_launcher(dir: &Path) -> Option<std::ffi::OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::var_os("PATH").unwrap_or_default();
        let git = std::env::split_paths(&path)
            .map(|d| d.join("git"))
            .find(|g| g.is_file())
            .expect("git is on PATH");
        fs::create_dir_all(dir).unwrap();
        let launcher = dir.join("git");
        fs::write(
            &launcher,
            format!("#!/bin/sh\n'{}' \"$@\"\n", git.display()),
        )
        .unwrap();
        fs::set_permissions(&launcher, fs::Permissions::from_mode(0o755)).unwrap();
        for attempt in 0.. {
            match Command::new(&launcher)
                .arg("--version")
                .stdin(std::process::Stdio::null())
                .output()
            {
                Ok(out) if out.status.success() => break,
                Err(e) if e.raw_os_error() == Some(26) && attempt < 50 => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                other => panic!("the git launcher could not be run: {other:?}"),
            }
        }
        let mut dirs = vec![dir.to_path_buf()];
        dirs.extend(std::env::split_paths(&path));
        Some(std::env::join_paths(dirs).unwrap())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        None
    }
}

#[test]
fn a_remote_that_never_answers_is_not_fetched_and_the_next_corpus_is_still_mirrored() {
    let l = Layout::new("watch-remote-stalled", false);
    let silent = Listener::start(Answer::Nothing);
    let second = run(
        "git",
        &l.home,
        &l.second,
        &["rev-list", "--max-parents=0", "--reverse", "HEAD"],
    );
    let second = second.trim();
    let stalled = l.base.join("stalled");
    let first = corpus(
        &l.home,
        &stalled,
        &format!("git://127.0.0.1:{}/never", silent.port),
        Some(second),
    );
    fs::write(
        l.home.join("ank/watch.yml"),
        format!(
            "schema: 1\nfetch: 1\nwatch:\n  {first}: {}\n  {second}: {}\n",
            stalled.display(),
            l.second.display()
        ),
    )
    .unwrap();

    // A ceiling far above any bound the watcher could declare, only so that
    // the defect fails the test instead of hanging it.
    let path = behind_a_launcher(&l.base.join("launcher"));
    let (ok, heard, took) =
        watch_once_within(&l.home, path.as_deref(), std::time::Duration::from_secs(60));
    // Nothing the watcher started outlives it: the git its bound stopped is
    // gone, and so is anything that git had started. Asked of the remote
    // before anything waits on the watcher's output, so that a git left
    // behind fails the test here instead of holding it (TASK-44c27a5c7d03).
    assert!(
        silent.accepted() > 0,
        "no git ever reached the silent remote"
    );
    let open = silent.still_open_after(std::time::Duration::from_secs(5));
    assert_eq!(
        open, 0,
        "ank watch --once exited and left {open} connection(s) to the remote that never answers \
         open 5s later: a git it started is still running"
    );
    let stderr = heard
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("ank watch --once exited and its standard error is still open 5s later");
    drop(silent);
    assert!(ok, "ank watch --once: {stderr}");
    let line = stderr
        .lines()
        .find(|line| line.contains(&*stalled.to_string_lossy()))
        .unwrap_or_else(|| panic!("nothing was said about the stalled corpus:\n{stderr}"));
    assert!(line.contains("not fetched"), "{line}");
    // The bound is read from what the watcher declares, `within <n>s`, and
    // never typed here: the run ends within it, with as much again for
    // everything else the run does -- the second fetch and both warmings.
    let bound: u64 = line
        .split("within ")
        .nth(1)
        .and_then(|rest| rest.split('s').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("the line declares no bound, `within <n>s`: {line}"));
    assert!(
        took < std::time::Duration::from_secs(bound * 2),
        "the run took {}s against a declared bound of {bound}s",
        took.as_secs()
    );
    assert_eq!(
        l.refs("refs/ank/watch/"),
        format!("refs/ank/watch/origin/claims/{T}\n"),
        "the corpus after the stalled one was not mirrored:\n{stderr}"
    );
}

/// The environment a credential helper is run with, which is the environment
/// of the git that runs it, read back as `NAME=value` lines.
fn helper_env(
    home: &Path,
    dir: &Path,
    args: &[&str],
    extra: &[(&str, &str)],
    dump: &Path,
) -> Vec<String> {
    let _ = fs::remove_file(dump);
    let helper = format!(
        "!f() {{ env > '{}'; }}; f",
        dump.to_str().unwrap().replace('\\', "/")
    );
    let mut c = spawn(ANK, home);
    c.args(args)
        .current_dir(dir)
        .env_remove("GIT_TERMINAL_PROMPT")
        .env_remove("GCM_INTERACTIVE")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "credential.helper")
        .env("GIT_CONFIG_VALUE_0", &helper)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for (k, v) in extra {
        c.env(k, v);
    }
    let _ = c.status().expect("the binary must have been built");
    let text = fs::read_to_string(dump)
        .unwrap_or_else(|e| panic!("ank {args:?} never ran the credential helper: {e}"));
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    lines.sort();
    lines
}

/// **Read from the spawned process, never from the source.** A remote answering
/// `401` makes git run the credential helper, and the helper writes the
/// environment it inherited from that git: once under `ank update --check`, the
/// CLI's one read of a remote that is not the corpus's, and once under `ank
/// watch --once`, the daemon's fetch. What the two say about prompting is the
/// same, and it says no.
#[test]
fn the_daemon_gives_git_the_environment_the_cli_gives_it() {
    let base = scratch::dir("watch-remote-env");
    let home = base.join("home");
    fs::create_dir_all(home.join("ank")).unwrap();
    let asking = Listener::start(Answer::Unauthorized);
    let url = format!("http://127.0.0.1:{}/private", asking.port);
    let dir = base.join("corpus");
    let identity = corpus(&home, &dir, &url, None);
    fs::write(
        home.join("ank/watch.yml"),
        format!(
            "schema: 1\nfetch: 1\nwatch:\n  {identity}: {}\n",
            dir.display()
        ),
    )
    .unwrap();
    let dump = base.join("helper.env");

    let cli = helper_env(
        &home,
        scratch::root(),
        &["update", "--check"],
        &[("ANK_UPDATE_REPOSITORY", &url)],
        &dump,
    );
    let daemon = helper_env(
        &home,
        scratch::root(),
        &["watch", "--once"],
        &[("ANK_AGENT", SECOND)],
        &dump,
    );
    drop(asking);

    // What git itself sets for where it runs, and the variables this test set
    // differently for the two verbs, are not what either verb gave git.
    let given = |env: &[String]| -> Vec<String> {
        env.iter()
            .filter(|l| {
                let name = l.split('=').next().unwrap_or("");
                !matches!(
                    name,
                    "PWD" | "OLDPWD" | "SHLVL" | "_" | "ANK_UPDATE_REPOSITORY" | "ANK_AGENT"
                ) && !name.starts_with("GIT_DIR")
                    && name != "GIT_PREFIX"
            })
            .cloned()
            .collect()
    };
    // Only the difference is printed: the rest is whoever runs the suite's
    // environment, and has no business in a failure message.
    let (daemon_given, cli_given) = (given(&daemon), given(&cli));
    let only_daemon: Vec<&String> = daemon_given
        .iter()
        .filter(|l| !cli_given.contains(l))
        .collect();
    let only_cli: Vec<&String> = cli_given
        .iter()
        .filter(|l| !daemon_given.contains(l))
        .collect();
    assert!(
        only_daemon.is_empty() && only_cli.is_empty(),
        "the daemon's git and the CLI's git were given different environments: \
         only the daemon's {only_daemon:#?}, only the CLI's {only_cli:#?}"
    );
    for wanted in ["GIT_TERMINAL_PROMPT=0", "GCM_INTERACTIVE=never"] {
        assert!(
            daemon.iter().any(|l| l == wanted),
            "the daemon's git was not given {wanted}"
        );
    }
}
