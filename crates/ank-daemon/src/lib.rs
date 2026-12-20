//! `ank watch`: it keeps declared corpora warm, and that is the whole of it
//! (ADR-4b45f344344f).
//!
//! **It answers no verb.** There is no query surface here, no socket, no
//! protocol and no subset of the CLI wearing a different name. A caller that
//! wants an answer runs `ank`, which finds a cache already warm.
//! ADR-fd98f4bc6dea settles that a second surface is a generated full
//! passthrough or it does not exist, and a daemon answering the three questions a board finds convenient
//! would be the curated subset that decision refused, arrived at from the other
//! direction.
//!
//! **Being *started* by a verb is not *answering* one, and the two readings of
//! that clause are worth separating here rather than in a commit message.** The
//! decision governs what this process serves: nothing asks it a question,
//! nothing receives an answer from it, and no caller can address it at all once
//! it is running. It says nothing about how it is spawned, and it never did --
//! a sibling executable was one spelling of a launch and `ank watch` is
//! another. What would break the clause is a verb that *queried* the watcher:
//! `ank watch --who-holds-what`, a status served out of this process, a socket
//! any flag could reach. There is none, the flag surface is exactly the four §4
//! lists, and not one of them asks this process about a corpus. So the fold
//! moves the file and leaves the clause where it was, in the same way
//! ADR-fd98f4bc6dea's fold of `ank mcp` moved a file and left the dispatch on
//! the far side of a process boundary.
//!
//! **This is a library, and the surface is the verb `ank watch`**
//! (ADR-1ea31c2f3c5a). It was a sibling executable, and the file folded into the
//! one binary every route carries for the reason ADR-8bd76e8d7c4e gave for
//! `tui`: a separate file is invisible to precisely the people it exists for,
//! and has to be distributed, documented and discovered as a third thing. What
//! folded with it is the search for `ank`: this process *is* `ank`, so
//! [`Address::exe`] is the dispatch's own `current_exe()`, and the beside-me /
//! `PATH` / `ANK_BIN` ladder the sibling needed, along with the wrong answer it
//! could have given, is gone.
//!
//! **What did not fold is the read.** [`warm`] still spawns
//! `ank find --repo <corpus> --json` per pass rather than linking the index, so
//! the daemon is not a second implementation of anything the CLI answers --
//! which is what keeps the first clause above true by construction, since a
//! process that has to run the CLI to learn anything has no dispatch of its own
//! to be a second one. `crates/ank-daemon/tests/dependencies.rs` reads that back
//! out of the build rather than trusting this paragraph.
//!
//! **Nothing depends on it.** Every verb behaves identically with this process
//! absent; its absence is never an error and no route makes running it a
//! condition of using ank. That is not modesty, it is what keeps one product
//! from becoming two: the installation without a daemon is the one every CI
//! runner, every container and every agent has, so it has to be the normal one,
//! made slower rather than made lesser.
//!
//! **It watches what it was handed.** The declaration is
//! [`declare::WATCH_FILE`], keyed on the repository identity of
//! ADR-621a7fd96ce1, held outside every repository. Nothing here walks a
//! filesystem looking for a corpus, in any direction, under any flag.
//!
//! **It mirrors `refs/ank/claims/*` and nothing else.** The one thing it writes into
//! somebody else's repository is a fetch into [`fetch::WATCH`], a namespace
//! no verb writes and every reader of the plane skips. No branch, no tag, no
//! working tree, no index of git's, and no local `refs/ank/claims`: a
//! background process that moved any of those in a repository where somebody is
//! working would be the source of surprises a coordination tool has no business
//! being. What it buys is that `ank status` stops reporting who holds what out
//! of somebody's last manual fetch.
//!
//! **A change it notices becomes an event** (TASK-2f7777a1fdff). The line on
//! stderr is for the person reading the log; the event is for the program that
//! wanted to know, and it goes onto the stream of
//! [`ank_contract::events`] -- a file beside `watch.yml`, which any reader may
//! follow and which asks nothing of this process. An event states which corpus
//! changed and what kind of change it was, and nothing else: no title, no
//! status, no entity content of any kind, because a watcher that carried those
//! would be a source of corpus data nothing generated from `COMMANDS` ever
//! validated. What changed is here; what it means is what the CLI answers.

mod declare;
mod fail;
mod fetch;
mod stream;
mod warm;

use ank_contract::events;
use ank_contract::ExitCode;
use declare::Declaration;
use fail::Result;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub use fail::Fail;

/// How often the declared corpora are looked at, when the caller names nothing.
///
/// A poll and not a subscription, because a subscription is a third-party crate
/// and §13 spends one on necessity: what this buys over a stat of a directory
/// holding a few hundred files is latency measured in milliseconds, on a
/// process whose entire purpose is latency nobody is required to care about.
///
/// Half a second is under the time a person takes to move from one command to
/// the next, and far above the cost of the walk, so the warm case is warm and
/// the idle case is invisible.
const DEFAULT_INTERVAL: Duration = Duration::from_millis(500);

/// Where the watcher reaches, resolved by the dispatch and never here.
///
/// The caller's foundation rather than this crate's: the verb names the binary
/// a warming runs, so this crate has one road out of the process and no search
/// to get it wrong. The corpora watched are what the reader declared in
/// [`declare::WATCH_FILE`]. The checkout the verb was started in, `here`, is
/// written into that declaration and is never watched around it
/// (ADR-f6b8e6539335), so what the loop reads stays the one file.
pub struct Address {
    /// The binary a warming runs. `std::env::current_exe()` of the process
    /// serving the verb -- see the note on [`warm`].
    pub exe: PathBuf,
    /// The remote a checkout's `refs/ank/claims/*` travel on, or `None` where
    /// it has none (ADR-b6fe84504ff2).
    ///
    /// **The CLI's own resolver, handed in rather than written twice.** Every
    /// verb routes its claims through it, and this crate may not link the CLI
    /// (`tests/dependencies.rs`), so the dispatch passes the function and the
    /// watcher mirrors from whatever it answers: a second resolver here would
    /// be a second answer to "where do claims live", free to drift from the
    /// first.
    ///
    /// Asked once per checkout when the watcher starts, and never per cycle: a
    /// cycle in a repository with no remote named `ank` runs exactly what it
    /// ran before that remote could exist, and a watcher started before
    /// `git remote add ank` mirrors origin until it is restarted.
    pub claims_remote: fn(&Path) -> Option<&'static str>,
    /// The checkout the verb was started in, found by the walk up every verb
    /// performs, or `None` outside one.
    ///
    /// **Added to the declaration, never watched on its own account**
    /// (ADR-f6b8e6539335). What the loop watches is still exactly what
    /// `watch.yml` says; this is only who may write one line of it.
    pub here: Option<PathBuf>,
}

pub use declare::Added;

/// Adds the checkout at `root` to this reader's `watch.yml`, and names the file
/// it was written in (ADR-f6b8e6539335). `ank init` calls this for the checkout
/// it initialised.
pub fn declare_checkout(root: &Path) -> Result<(Added, PathBuf)> {
    let file = declare::watch_path()?;
    Ok((declare::add(&file, root, &identity_of)?, file))
}

/// The four flags §4 gives this verb, as the dispatch parsed them.
///
/// **`interval` arrives as the caller typed it.** "not a number" and "zero
/// would spin rather than watch" are the watcher's own refusals and not the
/// parser's, so they are raised below, in the words they were raised in when
/// this was an executable of its own.
#[derive(Debug, Default)]
pub struct Options {
    /// `--list`: print what would be watched, and watch nothing.
    pub list: bool,
    /// `--once`: warm every declared corpus once, then return.
    pub once: bool,
    /// `--where`: print the declaration file this reader's environment names.
    pub location: bool,
    /// `--interval <ms>`: how often to look, as text.
    pub interval: Option<String>,
}

impl Options {
    /// The interval this reader asked for, or [`DEFAULT_INTERVAL`].
    fn interval(&self) -> Result<Duration> {
        let Some(ms) = self.interval.as_deref() else {
            return Ok(DEFAULT_INTERVAL);
        };
        let parsed: u64 = ms.parse().map_err(|_| {
            Fail::new(
                ExitCode::Environment,
                format!("--interval {ms} is not a number of milliseconds"),
            )
        })?;
        if parsed == 0 {
            return Err(Fail::new(
                ExitCode::Environment,
                "--interval 0 would spin rather than watch",
            )
            .with_hint("give it a number of milliseconds, or take the default of 500"));
        }
        Ok(Duration::from_millis(parsed))
    }
}

/// The verb, from the first refusal to the loop that does not return.
///
/// **Every refusal below is a refusal to start**, and each carries §4's
/// environment code with the exact correction, because a watcher that started
/// on a declaration it could not honour would be warming nothing while
/// reporting that it watches something.
///
/// `--help` and `--version` are not read here and no longer exist as flags of
/// this surface: `ank help watch` prints what §4 declares and `ank --version`
/// names the one build both halves come out of. A second copy of either, kept
/// in step by somebody remembering, is exactly what the fold removed.
pub fn run(
    address: &Address,
    opts: &Options,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode> {
    // Read before the declaration is, so a mistyped number is refused against
    // nothing rather than after a walk of somebody's checkouts.
    let interval = opts.interval()?;
    let path = declare::watch_path()?;
    if opts.location {
        let _ = writeln!(out, "{}", path.display());
        return Ok(ExitCode::Ok);
    }

    // **The checkout it was started in joins the declaration, and only that
    // one** (ADR-f6b8e6539335). `--list` writes nothing: it prints what would be
    // watched, and a listing that changed the answer it prints is not one.
    if !opts.list && ank_contract::env::watch_declare() {
        if let Some(root) = &address.here {
            match declare::add(&path, root, &identity_of)? {
                Added::Declared(identity) => {
                    let _ = writeln!(
                        err,
                        "declared {identity} {} in {}",
                        root.display(),
                        path.display()
                    );
                }
                Added::Unkeyed => {
                    let _ = writeln!(
                        err,
                        "{} has no commit yet, so there is no identity to declare it under",
                        root.display()
                    );
                }
                Added::Already(_) => {}
            }
        }
    }

    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Fail::new(
                ExitCode::Environment,
                format!("{} does not exist, so nothing is declared", path.display()),
            )
            .with_hint(
                "write schema: 1 and a watch: map of repository identity to the path of a \
                 checkout; ank status --json prints the identity under \"corpus\"",
            ))
        }
        Err(e) => {
            return Err(Fail::new(
                ExitCode::Environment,
                format!("{}: {e}", path.display()),
            ))
        }
    };
    let declared = declare::resolve(&text, &path, &identity_of)?;

    // **Nothing that resolves is still a refusal to start.** A watcher that
    // started with every entry skipped would be warming nothing while reporting
    // that it watches something; with one entry left it watches that one, and
    // the dead ones are named (ADR-b98049498b56).
    if declared.watch.is_empty() {
        for skipped in &declared.skipped {
            let _ = writeln!(err, "{skipped}");
        }
        return Err(Fail::new(
            ExitCode::Environment,
            format!(
                "nothing {} declares resolves, so there is nothing to watch",
                path.display()
            ),
        )
        .with_hint(
            "every entry is named above and stays in the file: restore the checkout, \
             or ank init in one to declare it",
        ));
    }

    if opts.list {
        report(&declared, address.claims_remote, out);
        return Ok(ExitCode::Ok);
    }

    watch(declared, &path, text, address, opts.once, interval, err);
    Ok(ExitCode::Ok)
}

/// What is watched, as text and only as text.
///
/// No colour here at all, under ADR-1f70ce2c3eac's split: the structure layer
/// is emitted identically to every reader, and this process has no half that
/// depends on who is reading -- its ordinary destination is a log file.
fn report(
    declared: &Declaration,
    claims_remote: fn(&Path) -> Option<&'static str>,
    out: &mut dyn Write,
) {
    let watched = &declared.watch;
    for skipped in &declared.skipped {
        let _ = writeln!(out, "{skipped}");
    }
    let mut roots = 0;
    // Each remote a mirror is read from, once, in the order first met.
    let mut remotes: Vec<&'static str> = Vec::new();
    for corpus in watched {
        let _ = writeln!(out, "corpus {}", corpus.identity);
        for root in &corpus.roots {
            let _ = writeln!(out, "  {}", root.display());
            roots += 1;
            let remote = mirrored_from(claims_remote, root);
            if !remotes.contains(&remote) {
                remotes.push(remote);
            }
        }
    }
    if remotes.is_empty() {
        remotes.push(fetch::ORIGIN);
    }
    let _ = writeln!(
        out,
        "watching {} {}, {} {}",
        watched.len(),
        if watched.len() == 1 {
            "corpus"
        } else {
            "corpora"
        },
        roots,
        if roots == 1 { "checkout" } else { "checkouts" },
    );
    // The number the reader stated, or the one they took by not stating it,
    // printed either way: an interval a listing leaves out is one a reader
    // discovers from their forge's rate limit.
    let mirrors: Vec<String> = remotes
        .iter()
        .map(|r| format!("{}claims/*", fetch::tracking(r)))
        .collect();
    let _ = writeln!(
        out,
        "mirroring {} every {}s",
        mirrors.join(" and "),
        declared.fetch.as_secs()
    );
}

/// The remote `root`'s claims are mirrored from: the one they travel on, and
/// `origin` where they travel on none yet.
///
/// `origin` and not "nothing" for a checkout with no remote, because that is
/// what every watcher did before ADR-b6fe84504ff2: ask each cycle whether
/// origin exists, so a solo checkout that gains one is mirrored from the next
/// cycle on without a restart.
fn mirrored_from(claims_remote: fn(&Path) -> Option<&'static str>, root: &Path) -> &'static str {
    claims_remote(root).unwrap_or(fetch::ORIGIN)
}

/// The identity a corpus is keyed on: the oldest root commit of `HEAD`
/// (ADR-621a7fd96ce1).
///
/// The same question `ank status --json` answers under `"corpus"`, asked the
/// same way -- `--reverse` so a history with several roots answers with the one
/// the repository began at, and against `HEAD` rather than `--all` so fetching
/// somebody's unrelated branch cannot rename this corpus.
///
/// **git is asked here and nowhere else in this crate.** A tree with no history
/// has no identity and says so, which is a refusal at startup rather than a
/// path silently standing in for a key.
fn identity_of(root: &Path) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-list", "--max-parents=0", "--reverse", "HEAD"])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// The loop: look, and read what moved.
///
/// The first pass warms every checkout unconditionally, because a daemon that
/// waited for a change before doing anything would leave the reader cold for
/// exactly as long as they were not editing -- which is most of the time, and
/// all of the time that matters after a `git checkout`. That pass is a warming
/// and not a change, so it says so: an event states what changed
/// (ADR-4b45f344344f), and a first sighting is not one.
///
/// **Two kinds of change, because there are two things to see.** The files
/// under `.ank/` moving is one; the mirror of somebody else's `refs/ank/*`
/// moving is the other, and they are not the same news -- the first is work in
/// this checkout, the second is a claim taken or released somewhere the reader
/// cannot see. Both go onto the stream under their own word, and neither says
/// what to do about it.
fn watch(
    mut declared: Declaration,
    file: &Path,
    mut text: String,
    address: &Address,
    once: bool,
    interval: Duration,
    err: &mut dyn Write,
) {
    let ank = address.exe.as_path();
    // Resolved once, and never per event: the directory a reader declared their
    // watch in is the directory their stream belongs in, and asking the
    // environment again every half-second would let the two answer differently.
    // A home the environment does not name is not a failure -- the declaration
    // was read out of one, so this is `None` only where something removed it --
    // and a watcher that stopped for want of a stream would have made the
    // stream a condition of the thing nothing depends on.
    let stream = stream::path();
    // Flattened once, so the state and the checkout it belongs to are one
    // value. The loop below indexes nothing.
    let mut posts: Vec<Post> = Vec::new();
    for skipped in &declared.skipped {
        let _ = writeln!(err, "{skipped}");
    }
    for corpus in &declared.watch {
        let _ = writeln!(
            err,
            "watching {} ({} {})",
            corpus.identity,
            corpus.roots.len(),
            if corpus.roots.len() == 1 {
                "checkout"
            } else {
                "checkouts"
            }
        );
        for root in &corpus.roots {
            posts.push(Post::new(&corpus.identity, root, address));
        }
    }
    loop {
        if !once {
            reload(file, &mut text, &mut declared, &mut posts, address, err);
        }
        for post in &mut posts {
            // **The mirror first, and on its own clock.** The warm poll is a
            // stat of a local directory twice a second; this is a round trip
            // against somebody's forge, so it runs on the interval the
            // declaration states and not on the one the poll uses.
            //
            // Per checkout rather than per corpus, because two roots under one
            // identity are two *clones* as readily as two worktrees, and two
            // clones are two repositories each holding its own mirror. Two
            // worktrees share a repository and so pay for one redundant fetch a
            // minute, which is the cheaper of the two ways to be wrong.
            if post
                .mirrored
                .is_none_or(|at| at.elapsed() >= declared.fetch)
            {
                if let Err(reason) = fetch::mirror(&post.root, post.remote) {
                    // Reported and never fatal: a dead network is a normal
                    // Tuesday, and nothing depends on this process.
                    let _ = writeln!(
                        err,
                        "{} {}: fetch: {reason}",
                        post.identity,
                        post.root.display()
                    );
                }
                // Stamped whichever way it went. A remote that is down stays
                // down for a while, and retrying it every poll would turn one
                // failure into a spin against a network that is not answering.
                post.mirrored = Some(Instant::now());
                // What the fetch left behind, compared with what was there
                // before it. git answers zero on a remote that had nothing new,
                // so "did anything move" is a question only the refs themselves
                // answer. The first reading is a sighting and not a change, for
                // the reason the first warming is not one.
                let now = fetch::mirrored(&post.root, post.remote);
                if post.refs.as_ref().is_some_and(|before| before != &now) {
                    report_change(&stream, post, events::Change::Refs, err);
                }
                post.refs = Some(now);
            }
            let now = warm::fingerprint(&warm::ank_dir(&post.root));
            let first = post.seen.is_none();
            let moved = post.seen.as_ref() != Some(&now);
            post.seen = Some(now);
            if !moved {
                continue;
            }
            if !first {
                report_change(&stream, post, events::Change::Entities, err);
            }
            // Degrades and never fails: nothing depends on this process, so one
            // corpus the CLI refuses costs a line and the next poll.
            if let Err(reason) = warm::warm(ank, &post.root) {
                let _ = writeln!(err, "{} {}: {reason}", post.identity, post.root.display());
            }
        }
        if once {
            return;
        }
        std::thread::sleep(interval);
    }
}

/// Reads the declaration again when its bytes moved, and watches what it now
/// says (ADR-f6b8e6539335).
///
/// A whole read and a comparison rather than a timestamp: the file is a few
/// lines, the poll already stats a directory per checkout, and bytes are the one
/// answer no filesystem's clock granularity can get wrong.
///
/// **A declaration that stops parsing changes nothing.** It is a line on
/// stderr, said once, and the last one that was read stays in force -- the
/// rule a failed fetch already follows, because nothing depends on this process
/// and a typo in the middle of an edit is not a reason to go cold. An entry that
/// no longer resolves is not such a declaration: it is skipped and named, and
/// the rest of the file is watched as it now reads (ADR-b98049498b56). A checkout
/// kept from one declaration to the next keeps its state, so it is not warmed
/// again or reported as changed for having been declared twice.
fn reload(
    file: &Path,
    text: &mut String,
    declared: &mut Declaration,
    posts: &mut Vec<Post>,
    address: &Address,
    err: &mut dyn Write,
) {
    let now = std::fs::read_to_string(file).unwrap_or_default();
    if now == *text {
        return;
    }
    *text = now;
    let next = match declare::resolve(text, file, &identity_of) {
        Ok(next) => next,
        Err(f) => {
            let _ = writeln!(
                err,
                "{}; still watching what was declared before",
                f.message
            );
            return;
        }
    };
    // Named at each re-read and not only at start (ADR-b98049498b56): the
    // reader editing the file is the reader reading this log.
    for skipped in &next.skipped {
        let _ = writeln!(err, "{skipped}");
    }
    let mut before = std::mem::take(posts);
    for corpus in &next.watch {
        for root in &corpus.roots {
            let kept = before
                .iter()
                .position(|p| p.identity == corpus.identity && p.root == *root);
            match kept {
                Some(at) => posts.push(before.swap_remove(at)),
                None => {
                    let _ = writeln!(err, "watching {} {}", corpus.identity, root.display());
                    posts.push(Post::new(&corpus.identity, root, address));
                }
            }
        }
    }
    for gone in before {
        let _ = writeln!(
            err,
            "no longer watching {} {}",
            gone.identity,
            gone.root.display()
        );
    }
    *declared = next;
}

/// Says what changed, to the person reading the log and to the program that
/// asked to be told.
///
/// Both, and in that order, because they are two audiences and not one. The
/// line on stderr names the checkout, which is what somebody debugging a
/// watcher needs; the event names the corpus and never the path, because a
/// corpus reached by two paths is one corpus (ADR-621a7fd96ce1) and a field
/// carrying a path is an invitation to key on one.
///
/// A stream that cannot be written costs a line and nothing else. Nothing
/// depends on this process, so nothing may be broken by the one part of it that
/// writes outside a repository.
fn report_change(
    stream: &Option<std::path::PathBuf>,
    post: &Post,
    change: events::Change,
    err: &mut dyn Write,
) {
    // What changed, and never what to do about it.
    let _ = writeln!(
        err,
        "changed {} {} {}",
        change.word(),
        post.identity,
        post.root.display()
    );
    let Some(path) = stream else { return };
    if let Err(reason) = stream::emit(path, &post.identity, change) {
        let _ = writeln!(err, "stream: {reason}");
    }
}

/// One checkout being watched, and what its `.ank/` looked like last time.
struct Post {
    identity: String,
    /// The remote this checkout's claims are mirrored from, settled when the
    /// watcher started.
    remote: &'static str,
    root: std::path::PathBuf,
    seen: Option<Vec<(String, u64, u128)>>,
    /// When `refs/ank/*` was last mirrored, or `None` for a checkout this
    /// process has not yet reached. `None` is due immediately, so `--once`
    /// mirrors once and a fresh start does not leave the reader a minute behind.
    mirrored: Option<Instant>,
    /// The tracking refs as the last mirror left them, or `None` for a checkout
    /// this process has not yet fetched for. A first reading is a sighting and
    /// not a change.
    refs: Option<Vec<String>>,
}

impl Post {
    /// A checkout not yet looked at: due for a warming and a mirror at once.
    fn new(identity: &str, root: &Path, address: &Address) -> Post {
        Post {
            identity: identity.to_string(),
            remote: mirrored_from(address.claims_remote, root),
            root: root.to_path_buf(),
            seen: None,
            mirrored: None,
            refs: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use declare::Watched;
    use std::path::PathBuf;

    fn interval(given: Option<&str>) -> Result<Duration> {
        Options {
            interval: given.map(str::to_string),
            ..Options::default()
        }
        .interval()
    }

    /// An unknown argument is the dispatch's refusal now, not this crate's:
    /// `ank watch --scan-everything` is refused by the parser against the flags
    /// §4 declares, in the words the CLI refuses every other verb's typo in.
    /// `an_unknown_flag_is_refused_by_the_verbs_own_surface` in
    /// `crates/ank-cli/tests/watch.rs` drives the binary to say so.
    #[test]
    fn an_interval_of_zero_is_refused_rather_than_spun() {
        let err = interval(Some("0")).unwrap_err();
        assert_eq!(err.code, ExitCode::Environment);
        assert!(err.message.contains("would spin"), "{err:?}");
    }

    /// The other half, and the reason the flag arrives as text: the parser
    /// knows `--interval` takes a value and nothing more, so what a number has
    /// to be is answered where the number is used.
    #[test]
    fn an_interval_that_is_not_a_number_is_refused_by_name() {
        let err = interval(Some("half a second")).unwrap_err();
        assert_eq!(err.code, ExitCode::Environment);
        assert!(err.message.contains("half a second"), "{err:?}");
    }

    #[test]
    fn an_interval_nobody_stated_is_the_default() {
        assert_eq!(interval(None).unwrap(), DEFAULT_INTERVAL);
        assert_eq!(interval(Some("50")).unwrap(), Duration::from_millis(50));
    }

    #[test]
    fn the_listing_counts_corpora_and_checkouts() {
        let declared = Declaration {
            fetch: Duration::from_secs(60),
            watch: vec![Watched {
                identity: "a".repeat(40),
                roots: vec![PathBuf::from("/one"), PathBuf::from("/two")],
            }],
            skipped: Vec::new(),
        };
        let mut out = Vec::new();
        report(&declared, |_| None, &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("watching 1 corpus, 2 checkouts"), "{text}");
        assert!(
            text.contains("mirroring refs/ank/watch/origin/claims/* every 60s"),
            "{text}"
        );
    }
}
