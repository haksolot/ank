//! The one thing this process writes into somebody else's repository
//! (ADR-4b45f344344f).
//!
//! **A tracking namespace, and never the corpus's own.** `init` wires
//! `+refs/ank/*:refs/ank/*`, so the fetch a person runs by hand lands the
//! remote's refs on top of this clone's. That is a person choosing to
//! synchronise. A background process doing the same thing would be rewriting
//! the coordination plane underneath whoever is working in the tree, and
//! `refs/ank/claims/<id>` is the ref a live claim of theirs sits on. So the
//! destination is [`tracking`]: a mirror the CLI reads and nobody claims
//! against, in a namespace no verb writes.
//!
//! **Narrow on purpose.** `refs/ank/claims/*` is the one namespace a reader of
//! the mirror serves: `status` reads who holds what in another clone, and no
//! verb reads a mirrored proof, which arrives with the branch that carries it
//! (ADR-4b45f344344f). A mirror carries only what a reader serves, so the
//! proofs, and whatever else the remote keeps under `refs/ank/`, are never
//! moved. Nobody rebases onto `refs/ank/` either. A full fetch would keep drift from the default
//! branch accurate too, which is tempting and is refused: a background process
//! that updates branches in a repository where somebody is working is a source
//! of surprises a coordination tool has no business being.
//!
//! **Everything git would otherwise do on the side is turned off.** `--no-tags`
//! because tag auto-following would bring tags in as a side effect of
//! downloading objects, and a tag that appeared while nobody asked is exactly
//! the surprise above. `--no-write-fetch-head` because `FETCH_HEAD` is a file
//! the person's next `git merge FETCH_HEAD` reads. `--prune` because a claim
//! released on the remote has to *disappear* here, and a mirror that only ever
//! grows reports holders who let go an hour ago.
//!
//! **It never asks, and it never waits past [`BOUND`].** A null stdin does not
//! stop git from asking: it opens the terminal for a credential, and Git
//! Credential Manager opens a window. The loop is serial, so one remote waiting
//! on an answer nobody gives froze every corpus declared after it (issue #875,
//! reproduced in TASK-d0f572625502's log). So git is given [`NO_PROMPT`], the
//! environment the CLI gives the one read it makes of a remote that is not the
//! corpus's, and a fetch still running at [`BOUND`] is killed and reported as
//! not fetched.
//!
//! **A failure is a line and never an exit.** The daemon is optional by
//! construction, so a dead network downgrades what it offers and never stops
//! it, and never reaches the exit code of anything the person is running.

use std::io::Read as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The environment every fetch runs under: git asks nothing on its own
/// behalf, and neither does Git Credential Manager. A remote that wants a
/// credential nobody cached is a remote that cannot be read right now.
///
/// **The CLI's, written twice and held equal by a test.** This crate may not
/// link the CLI (`tests/dependencies.rs`), so `crates/ank-cli/src/git.rs`
/// carries the same pairs, and `tests/watch_remote.rs` reads the environment
/// both gits were actually given out of a credential helper they ran -- from
/// the processes, never from these lines.
///
/// No `GIT_SSH_COMMAND`: setting it would override the `core.sshCommand` a
/// person configured, which is not the watcher's to take away. An ssh that
/// waits on a host key is held by [`BOUND`] like any remote that never answers.
pub const NO_PROMPT: [(&str, &str); 2] =
    [("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never")];

/// How long one fetch may run before it is killed and reported as not
/// fetched, so that one remote costs the corpora after it this and no more.
///
/// The fetch carries one namespace of small refs, `refs/ank/claims/*`, and
/// finishes in well under a second against a forge that answers; ten seconds
/// is a remote that is not answering. Stated in the line that reports it, so a
/// reader -- and the test -- reads the bound from the watcher and not from here.
pub const BOUND: Duration = Duration::from_secs(10);

/// How often a running fetch is looked at: often enough that a fetch which
/// ended is seen at once, rarely enough to cost nothing beside it.
const LOOK: Duration = Duration::from_millis(20);

/// Where every mirror lives: `refs/ank/watch/<remote>/`, one directory per
/// remote, and the remote's claims under its `claims/`.
///
/// Under `refs/ank/` rather than beside it, because ADR-85e6ff5b8b7c gives this
/// project one ref namespace and a second one would be a second answer to
/// "which refs are ank's". Inert to every verb: each reader of the plane strips
/// `refs/ank/claims/` or `refs/ank/proof/` and skips what matches neither, so a
/// build of the CLI that knows nothing about this mirror behaves exactly as it
/// did before one existed.
///
/// The remote is named in the path for the reason the CLI names it rather than
/// discovering it: a mirror whose refs do not say where they came from could
/// not gain a second source without renaming the first, and it has -- `origin`,
/// or the `ank` remote that carries claims when there is one (ADR-b6fe84504ff2).
pub const WATCH: &str = "refs/ank/watch/";

/// The remote a checkout's claims are mirrored from when nothing says
/// otherwise: the one a checkout with no coordination remote arbitrates
/// through, and the one every watcher mirrored before ADR-b6fe84504ff2.
pub const ORIGIN: &str = "origin";

/// The mirror of `remote`: [`WATCH`]`<remote>/`.
pub fn tracking(remote: &str) -> String {
    format!("{WATCH}{remote}/")
}

/// The one namespace of the remote the mirror carries.
const CLAIMS: &str = "refs/ank/claims/";

/// Whether this repository has `remote`, the one its claims travel on.
///
/// **Absence is not a failure**, exactly as it is for the CLI: a repository
/// with no remote is the mode every solo checkout is in, and a watcher that
/// complained once a minute about it would be reporting a configuration nobody
/// got wrong.
///
/// Asked every cycle, of the remote resolved at startup: a remote added or
/// removed while the watcher runs is seen at the next cycle, as `origin` always
/// was. Which remote that is was settled once, and is not asked again here.
fn has_remote(root: &Path, remote: &str) -> bool {
    Command::new("git")
        .args(["config", "--get", &format!("remote.{remote}.url")])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// What one fetch cycle did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The remote answered and the mirror is current.
    Ok,
    /// There is no remote to mirror, which is the nominal state of a solo
    /// checkout and not a fault.
    NoRemote,
}

/// Mirrors `refs/ank/claims/*` of `remote` into [`tracking`]`(remote)claims/`,
/// and touches nothing else.
///
/// `--prune` reaches only the destination of the refspec, so a ref an older
/// build mirrored beside the claims stays where it is: removing it is a
/// person's act, one ref by name (ADR-4b45f344344f).
///
/// `--refmap=`, empty, because a refspec on the command line does not stop git
/// updating the remote-tracking refs the *configured* refspecs map the fetched
/// refs to. `init`'s `+refs/ank/*:refs/ank/*` maps `refs/ank/claims/*` onto
/// itself, so without it a cycle rewrote this clone's own claims from the
/// remote and brought other clones' onto the local plane (TASK-625d3bf0c9a1),
/// which is the one thing ADR-24e21cb83793 says the watcher never does.
///
/// `Err` says *not fetched* and carries the first line of git's own complaint,
/// which is what a person reading the log needs and is never parsed by anything
/// here: the exit code is what decided, as ADR-9307e5d214a7 requires. A fetch
/// still running at [`BOUND`] is killed, and its `Err` names the bound.
pub fn mirror(root: &Path, remote: &str) -> Result<Fetched, String> {
    if !has_remote(root, remote) {
        return Ok(Fetched::NoRemote);
    }
    let spec = format!("+{CLAIMS}*:{}claims/*", tracking(remote));
    let mut command = Command::new("git");
    command
        .args([
            "fetch",
            "--quiet",
            "--prune",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--refmap=",
            remote,
            spec.as_str(),
        ])
        .envs(NO_PROMPT)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    tree::own_group(&mut command);
    let mut child = command.spawn().map_err(|e| format!("git fetch: {e}"))?;
    let tree = tree::Tree::around(&child);
    // Read on a thread of its own, so a git with a lot to say never blocks on
    // a full pipe while this side waits for it to exit. Joined only once git
    // has exited: after a kill, whatever git started may still hold the pipe,
    // and waiting for it would be the wait this function exists to bound.
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let said = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.read_to_end(&mut text);
        text
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < BOUND => std::thread::sleep(LOOK),
            Ok(None) | Err(_) => {
                tree.kill(&mut child);
                return Err(format!(
                    "not fetched, {remote} gave no answer within {}s",
                    BOUND.as_secs()
                ));
            }
        }
    };
    if status.success() {
        return Ok(Fetched::Ok);
    }
    let said = said.join().unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    Err(format!(
        "not fetched, {}",
        said.lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("no reason given")
    ))
}

/// Everything one fetch started, so that the bound stops all of it.
///
/// **Killing the process spawned is not killing the fetch.** On Windows the
/// `git` found on `PATH` is Git for Windows' launcher, `bin\\git.exe` or
/// `cmd\\git.exe`, which runs the real git as a child of its own: the kill at
/// [`BOUND`] took the launcher, and the git doing the fetch stayed connected to
/// the remote that never answered and kept the standard error ank had
/// inherited, which every inheritable handle on Windows passes down. The
/// stalled-remote test joined that pipe before closing its listener and waited
/// for two hours (TASK-44c27a5c7d03, probe run 50658178922). Any launcher that
/// does not `exec` does the same on Unix.
///
/// So the fetch is a tree and is stopped as one, as a verifier is
/// (TASK-35b2c8095410): on Unix git leads a process group of its own, and the
/// group is sent `SIGKILL`; on Windows git is held in a job object from the
/// moment it is spawned, and the job is terminated. A process joins its
/// creator's job when it is created, so the job reaches the real git whatever
/// becomes of the launcher; the instant between the spawn and the assignment
/// is far shorter than a launcher takes to load before it can create anything.
///
/// **Two `unsafe` blocks, and why they are worth them.** The standard library
/// signals no process group and states no job object, and this crate takes no
/// dependency the tree did not already carry, nor spawns anything but `git`
/// and the binary it was handed (`tests/dependencies.rs`). `kill(2)` is libc's
/// and the job calls are kernel32's, both already linked by std, on a pid or a
/// handle this module owns or borrows for the duration of the call.
mod tree {
    use std::process::{Child, Command};

    /// Makes the command lead a process group of its own on Unix, so that
    /// [`Tree::kill`] can reach everything it starts. Nothing on Windows, where
    /// the job does that.
    pub fn own_group(command: &mut Command) {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(not(unix))]
        let _ = command;
    }

    pub struct Tree {
        #[cfg(windows)]
        job: Option<job::Job>,
    }

    impl Tree {
        /// What reaches every process `child` starts from now on.
        pub fn around(child: &Child) -> Tree {
            #[cfg(windows)]
            {
                Tree {
                    job: job::Job::around(child),
                }
            }
            #[cfg(not(windows))]
            {
                let _ = child;
                Tree {}
            }
        }

        /// Kills `child` and everything it started, then reaps `child`.
        pub fn kill(self, child: &mut Child) {
            #[cfg(unix)]
            {
                extern "C" {
                    fn kill(pid: i32, signal: i32) -> i32;
                }
                if let Ok(pid) = i32::try_from(child.id()) {
                    // SAFETY: `pid` leads the group `own_group` gave it, and
                    // `child` is not yet reaped, so the group cannot have been
                    // recycled; 9 is SIGKILL on every Unix.
                    unsafe {
                        kill(-pid, 9);
                    }
                }
            }
            #[cfg(windows)]
            {
                if let Some(job) = &self.job {
                    job.terminate();
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    #[cfg(windows)]
    mod job {
        use std::ffi::c_void;
        use std::os::windows::io::AsRawHandle;

        #[link(name = "kernel32")]
        extern "system" {
            fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
            fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
            fn TerminateJobObject(job: *mut c_void, exit_code: u32) -> i32;
            fn CloseHandle(handle: *mut c_void) -> i32;
        }

        pub struct Job(*mut c_void);

        impl Job {
            /// A new job holding `child`, or `None` when either call fails.
            pub fn around(child: &std::process::Child) -> Option<Job> {
                // SAFETY: both pointers may be null, which asks for an unnamed
                // job with default security; a null return is a failure and is
                // never used as a handle.
                let handle = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
                if handle.is_null() {
                    return None;
                }
                let job = Job(handle);
                // SAFETY: `job.0` is the handle just created and owned here,
                // and the process handle is `child`'s, valid while it is
                // borrowed.
                let assigned =
                    unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle().cast()) } != 0;
                assigned.then_some(job)
            }

            /// Terminates every process in the job.
            pub fn terminate(&self) {
                // SAFETY: `self.0` is a job handle this value owns and has not
                // closed.
                unsafe {
                    TerminateJobObject(self.0, 1);
                }
            }
        }

        impl Drop for Job {
            fn drop(&mut self) {
                // SAFETY: the handle is owned by this value and closed only
                // here.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

/// What the mirror of `remote` holds right now: every tracking ref with the
/// object it points at, one per line, sorted as git sorts them.
///
/// This is how a change to somebody else's claims becomes news. The fetch above
/// says whether git succeeded, never whether anything moved -- `--quiet` and a
/// zero exit are the same on a remote that has not changed since the last
/// minute -- so what moved is answered by looking, and looking is one
/// `for-each-ref` per fetch cycle rather than per poll.
///
/// A repository git cannot answer about reads as an empty mirror, which is what
/// a repository with no tracking refs is. The caller compares two readings and
/// nothing else, so a failure costs a comparison that says "unchanged" and never
/// a wrong event.
pub fn mirrored(root: &Path, remote: &str) -> Vec<String> {
    Command::new("git")
        .args([
            "for-each-ref",
            "--format=%(refname)%09%(objectname)",
            &tracking(remote),
        ])
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracking_namespace_is_neither_of_the_two_the_cli_reads() {
        // The property that makes this mirror inert to every existing verb:
        // `context::plane` strips these two prefixes and skips whatever matches
        // neither. If this ever started with one of them, a mirrored claim
        // would read as a claim taken in this clone.
        for remote in [ORIGIN, "ank"] {
            let tracking = tracking(remote);
            assert!(!tracking.starts_with("refs/ank/claims/"));
            assert!(!tracking.starts_with("refs/ank/proof/"));
            assert!(tracking.starts_with("refs/ank/"));
            assert!(tracking.ends_with('/'));
        }
    }
}
