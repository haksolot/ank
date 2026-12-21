//! Minimal git runner (§12).
//!
//! Ank calls the git binary, never a library: `accept` and `check` rest on
//! signing, and `git commit -S` / `git verify-commit` are three lines where a
//! cryptographic reimplementation would be a project. The counterpart is the
//! discipline imposed by ADR-9307e5d214a7: **plumbing only**, never porcelain,
//! whose output offers no stability contract across versions.
//!
//! A broken git environment is not a failure of the agent's work: absence, too
//! old a version and a directory outside a repository all exit with code 9,
//! with the exact command to run.

use crate::cli::CliError;
use ank_contract::ExitCode;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Mutex, OnceLock};

/// Floor imposed by SSH signing and `gpg.ssh.allowedSignersFile`.
pub const MIN_VERSION: (u32, u32) = (2, 34);

const INSTALL_URL: &str = "https://git-scm.com/downloads";

/// Allowed plumbing subcommands. The rule is the criterion carried by
/// ADR-9307e5d214a7 — a command is usable only if its output is stable by
/// contract across git versions — and this list is its application, kept
/// explicit so that reaching for porcelain is a visible act in review rather
/// than an oversight. A closed list goes stale at every new need; the
/// criterion is what decides.
const PLUMBING: &[&str] = &[
    "update-ref",
    "rev-parse",
    // `rev-list` and not `log`: the porcelain is `log`, and its output carries
    // no stability contract. `rev-list` prints one object name per line and has
    // since it was git's original commit walker.
    "rev-list",
    "symbolic-ref",
    "merge-base",
    "verify-commit",
    // `verify-commit`'s twin for a tag object, which is what a ratification
    // has been since ADR-5e47007a75be, and that decision names it as the
    // verifier. What is read is its `--raw` standard error, which is gpg's
    // `[GNUPG:]` status protocol or ssh-keygen's verdict line: the same text
    // git itself parses for `%G?`, and stable by the verifier's contract rather
    // than by a rendering git chose for a reader.
    "verify-tag",
    "hash-object",
    "cat-file",
    "for-each-ref",
    "config",
    "--version",
    // `diff-tree` and not `show` or `log --name-status`: the porcelain pair
    // format their output for a reader, `diff-tree` for a program. Its
    // `--name-status` records have carried the same shape since rename
    // detection existed, and `-z` removes the one part that was ever
    // version-dependent — the C-quoting of an unusual path.
    "diff-tree",
    // The three level 1 needs (§7), each admitted on the criterion rather than
    // on convenience. `push` signals a refused compare-and-swap by its exit
    // code, which is the same contract `update-ref` is trusted for, and
    // `--force-with-lease` is what makes the swap explicit rather than
    // inferred. `ls-remote` prints `<oid>\t<refname>` per line and has since it
    // existed. `fetch` is read for its exit code alone, never parsed.
    "push",
    "fetch",
    "ls-remote",
    // `-z` prints one NUL-terminated relative path per record and has since
    // `-z` existed; nothing about the format is the porcelain rendering the
    // rule excludes. Admitted for [`worktree_files`], which asks it the
    // question `.gitignore` already answers instead of re-deriving the
    // answer with a directory walk of its own.
    "ls-files",
];

/// The verb an invocation actually runs, skipping the leading `-c <key>=<value>`
/// pairs.
///
/// Those pairs exist for one caller — [`signature_of`], which has to hand git a
/// configuration the repository must not be made to carry permanently — and the
/// plumbing rule is about the command whose output we parse, not about the
/// configuration it runs under. Reading `args[0]` blindly would have made `-c`
/// look like porcelain and fired the assertion on a correct call.
fn verb_of<'a>(args: &'a [&'a str]) -> Option<&'a str> {
    let mut rest = args;
    while let Some(("-c", tail)) = rest.split_first().map(|(h, t)| (*h, t)) {
        // `-c` takes one argument; dropping both is what leaves the verb first.
        rest = tail.get(1..).unwrap_or(&[]);
    }
    rest.first().copied()
}

pub type Result<T> = std::result::Result<T, CliError>;

fn env_missing() -> CliError {
    CliError::new(ExitCode::Environment, "git not found in PATH").with_hint(INSTALL_URL)
}

/// Runs git in `cwd` and hands back the raw outcome, exit code included.
///
/// Several primitives below read a non-zero code as an answer rather than a
/// failure — `merge-base --is-ancestor` says "no" with a 1, `symbolic-ref`
/// says "absent" the same way — so the success check cannot live here.
///
/// Public for the same reason: `update-ref` signals a lost compare-and-swap by
/// its exit code, and that signal is what `claim`'s code 4 rests on (§7).
/// Reaching it through [`run`] would mean reading the distinction back out of
/// stderr, which is exactly the fragility the plumbing rule exists to avoid.
pub fn output(cwd: &Path, args: &[&str]) -> Result<Output> {
    debug_assert!(
        verb_of(args)
            .map(|a| PLUMBING.contains(&a))
            .unwrap_or(false),
        "porcelain forbidden (ADR-9307e5d214a7): {args:?}"
    );
    if verb_of(args).is_some_and(moves_refs) {
        forget();
    }
    if let Some(read) = files::answer(cwd, args) {
        return Ok(read);
    }
    Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                env_missing()
            } else {
                CliError::new(
                    ExitCode::Environment,
                    format!("git {}: {e}", args.join(" ")),
                )
            }
        })
}

/// The environment error for a git command that failed for a reason we did not
/// expect. Public alongside [`output`]: a caller reading exit codes itself
/// still needs one single way to say "git broke", stderr included.
pub fn failed(args: &[&str], out: &Output) -> CliError {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    CliError::new(
        ExitCode::Environment,
        format!("git {} failed: {stderr}", args.join(" ")),
    )
}

/// Runs git in `cwd`. Returns standard output with trailing whitespace
/// trimmed. A non-zero exit code yields the error along with stderr.
pub fn run(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = output(cwd, args)?;
    if !out.status.success() {
        return Err(failed(args, &out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

// ---------------------------------------------------------------------------
// The remote, and the compare-and-swap that crosses clones (§7, level 1)
// ---------------------------------------------------------------------------

/// The remote claims are arbitrated through, or `None` for a repository that
/// has none.
///
/// **Absence is level 0 and not a failure.** A repository with no remote is the
/// default mode and the only one that ever shipped before this: it must stay
/// silent, or every solo `claim` would carry a warning about a network nobody
/// asked for. What warns is a remote that exists and cannot be reached.
///
/// `origin` by name rather than by discovery. §7 says "any existing remote",
/// and picking one out of several would be a rule nobody declared; `origin` is
/// what `init` writes the `refs/ank/*` refspec for, and it is the name every
/// clone already has.
pub fn remote(cwd: &Path) -> Result<Option<String>> {
    let out = output(cwd, &["config", "--get", "remote.origin.url"])?;
    if !out.status.success() {
        return Ok(None);
    }
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!url.is_empty()).then_some(url))
}

/// The remote every ref but the claims travels on, and the one code state is
/// read from (ADR-b6fe84504ff2).
pub const ORIGIN: &str = "origin";

/// The remote that carries `refs/ank/claims/*` when the repository has one by
/// that name (ADR-b6fe84504ff2). A name and not a key: `git remote add ank
/// <url>` is the whole setup, and `status` says when it is in force.
pub const COORDINATION: &str = "ank";

/// The remote `refname` is read from and written to, or `None` when the
/// repository has nowhere to carry it and the ref in this clone is the whole of
/// it (level 0).
///
/// **Keyed on the ref's namespace** (ADR-b6fe84504ff2). A claim goes to `ank`
/// when that remote has a URL and to origin otherwise; every other ref --
/// ratifications, proofs, anything else under `refs/ank/` -- goes to origin
/// only, so with `ank` and no origin it stays local. Those keep asking exactly
/// what [`remote`] asked before a coordination remote existed, one process.
///
/// A claim costs one process too: the question that was `--get
/// remote.origin.url` names both remotes in one `--get-regexp`, so a clone with
/// origin alone starts what it always started and reaches the network with
/// the same arguments. Exit 1 is "no such key", the empty answer.
pub fn remote_for(cwd: &Path, refname: &str) -> Result<Option<&'static str>> {
    // Claim records and completion records alike: both live under it.
    if !refname.starts_with(crate::claim::CLAIMS_PREFIX) {
        return Ok(remote(cwd)?.map(|_| ORIGIN));
    }
    let out = output(
        cwd,
        &["config", "--get-regexp", r"^remote\.(origin|ank)\.url$"],
    )?;
    let said = String::from_utf8_lossy(&out.stdout);
    let has = |name: &str| {
        said.lines().any(|line| {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            key == format!("remote.{name}.url") && !value.trim().is_empty()
        })
    };
    Ok(if has(COORDINATION) {
        Some(COORDINATION)
    } else if has(ORIGIN) {
        Some(ORIGIN)
    } else {
        None
    })
}

/// What a push of a claim ref did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushed {
    /// The remote took it: what this clone wrote holds repository-wide.
    Ok,
    /// The remote refused the swap — another clone got there first. The object
    /// it holds instead, when `ls-remote` could name it.
    Refused { holds: Option<String> },
    /// The remote exists and could not be reached. Degrade, do not fail (§2):
    /// the write stands locally and the caller says so out loud.
    Unreachable { reason: String },
    /// The remote refused the write for a reason of its own -- a hook, a
    /// ruleset, a credential -- while still holding exactly what the push
    /// expected (ADR-aaee5307b34c). Nobody won anything: it is neither a lost
    /// race nor an unreachable remote. `reason` is what `push --porcelain`
    /// printed in parentheses, carried verbatim and given no meaning.
    Rejected { reason: String },
}

/// Pushes a ref under `refs/ank/*` with a lease, which is the compare-and-swap
/// of §7 crossing clones.
///
/// Named for the ref and not for the claim: it carries claim records,
/// completion records and detached proofs alike (ADR-493471d64ba0), and a
/// helper called `push_claim` while pushing a proof would be a comment that
/// lies in the one place a reader checks first.
///
/// `expect` is the object the caller read before writing, exactly as it is for
/// the local `update-ref`: `None` means the ref must not exist on the remote.
/// Git spells that as `--force-with-lease=<ref>:<expect>` with an empty
/// expectation, and the check runs server-side and atomically, so two clones
/// racing produce one winner without either trusting the other.
///
/// `new` of `None` is a deletion, which `release` and `close` need: a ref left
/// behind on the remote makes a handed-back task unclaimable everywhere else
/// until its TTL runs out — a state this change would otherwise create.
///
/// **A lost race, a refusal and an unreachable remote are told apart by asking,
/// never by reading stderr** (ADR-aaee5307b34c). Push's stderr is prose written
/// for people, and parsing it would be the fragility ADR-9307e5d214a7 exists to
/// prevent. So a failure is followed by one `ls-remote` of the same ref: no
/// answer means the remote is what failed; an answer other than `expect` means
/// the swap genuinely lost; an answer still equal to `expect`, on a push whose
/// porcelain status line says `remote rejected`, means the remote refused the
/// write. That line, on stdout, is the one thing read from the push, and only
/// for its reason: the state decides, so a swap lost on the server -- which git
/// also reports as `remote rejected` -- still reads as a loss. It costs a round
/// trip on the failing path only.
pub fn push_ref(
    cwd: &Path,
    remote: &str,
    refname: &str,
    new: Option<&str>,
    expect: Option<&str>,
) -> Result<Pushed> {
    let lease = format!("--force-with-lease={refname}:{}", expect.unwrap_or(""));
    let spec = match new {
        Some(object) => format!("{object}:{refname}"),
        None => format!(":{refname}"),
    };
    let args = ["push", "--porcelain", lease.as_str(), remote, spec.as_str()];
    let out = output(cwd, &args)?;
    if out.status.success() {
        return Ok(Pushed::Ok);
    }
    match ls_remote(cwd, remote, refname) {
        Ok(holds) if holds.as_deref() == expect => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            match remote_rejection(&stdout, refname) {
                Some(reason) => Ok(Pushed::Rejected { reason }),
                // **No status line and the ref where the lease said: the push
                // never reached the remote's update** (ADR-92bb0266b376). A
                // missing credential or a URL readable and not writable ends
                // before report-status, and nobody won anything. There is no
                // reason to carry, and stderr stays unread, so what is carried
                // is the command that shows git's own diagnosis.
                None if status_line(&stdout, refname).is_none() => Ok(Pushed::Rejected {
                    reason: format!(
                        "the push never reached the remote's update; \
                         `git push --dry-run {remote} {}` shows why",
                        match new {
                            Some(object) => format!("+{object}:{refname}"),
                            None => format!(":{refname}"),
                        }
                    ),
                }),
                None => Ok(Pushed::Refused { holds }),
            }
        }
        Ok(holds) => Ok(Pushed::Refused { holds }),
        // The remote could not be interrogated either, so the push failure was
        // never about contention.
        Err(_) => Ok(Pushed::Unreachable {
            reason: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        }),
    }
}

/// The reason the remote gave for refusing `refname`, read from the stdout of
/// `push --porcelain`, or `None` when that output carries no `remote rejected`
/// line for the ref.
///
/// One line per ref, `<flag>\t<from>:<to>\t<summary> (<reason>)`, tab-separated
/// and documented as machine-readable by git-push(1), which is what makes it
/// admissible beside `ls-remote`'s `<oid>\t<refname>` (ADR-aaee5307b34c). Only a
/// `!` line whose summary is `[remote rejected]` counts: a client-side
/// `[rejected] (stale info)` is a lease that did not hold, which the state
/// already answers, and nothing on stderr -- `remote:` text included -- is ever
/// consulted.
fn remote_rejection(porcelain: &str, refname: &str) -> Option<String> {
    let (flag, summary) = status_line(porcelain, refname)?;
    if flag != "!" {
        return None;
    }
    let reason = summary.strip_prefix("[remote rejected]")?.trim();
    let reason = reason
        .strip_prefix('(')
        .and_then(|r| r.strip_suffix(')'))
        .unwrap_or(reason);
    Some(reason.to_string())
}

/// The flag and summary of `refname`'s status line in the stdout of
/// `push --porcelain`, or `None` when that output has no line for the ref.
fn status_line<'a>(porcelain: &'a str, refname: &str) -> Option<(&'a str, &'a str)> {
    porcelain.lines().find_map(|line| {
        let mut fields = line.split('\t');
        let (flag, refs, summary) = (fields.next()?, fields.next()?, fields.next()?);
        (refs.rsplit_once(':')?.1 == refname).then_some((flag, summary))
    })
}

/// The object the remote holds at `refname`, or `None` when the ref is absent
/// there. An unreachable remote is an error, which is what tells `push_ref`
/// which kind of failure it just had.
///
/// One line per ref, `<oid>\t<refname>`, which is what makes `ls-remote`
/// admissible under ADR-9307e5d214a7.
pub fn ls_remote(cwd: &Path, remote: &str, refname: &str) -> Result<Option<String>> {
    let args = ["ls-remote", remote, refname];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .find_map(|l| l.split_whitespace().next().map(str::to_string)))
}

/// Every ref the remote holds under `pattern`, with the object each points at.
///
/// The plural of [`ls_remote`], and the reading half of `status --remote`
/// (ADR-47e2ac102f58): a reader that wants the whole claims namespace asks for
/// it once rather than once per task, and it **never fetches** — writing refs
/// into this clone as a side effect of a question would be a reader sanitising
/// the plane underneath everybody else.
///
/// What that costs is exact and worth stating here, where the caller reads it:
/// `ls-remote` carries names and objects, not contents. A claim ref this clone
/// has never fetched has no object here to `cat-file`, so who holds it and until
/// when are unknowable without the fetch. The ref's existence is the answer, and
/// it is the one the question was about.
///
/// An unreachable remote, or none at all, is an **error** and not an empty list:
/// "origin holds no claim" and "origin was not read" are different answers, and
/// a caller that cannot tell them apart would print the first when it means the
/// second.
pub fn ls_remote_refs(cwd: &Path, remote: &str, pattern: &str) -> Result<Vec<AnkRef>> {
    let args = ["ls-remote", remote, pattern];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut refs = Vec::new();
    for line in text.lines() {
        // `<oid>\t<refname>`, the same two fields `for-each-ref` is asked for
        // above, and the same tab: it cannot appear in a ref name.
        let Some((object, name)) = line.trim_end().split_once('\t') else {
            continue;
        };
        refs.push(AnkRef {
            name: name.to_string(),
            object: object.to_string(),
        });
    }
    Ok(refs)
}

/// Every file this worktree's git considers relevant, tracked or not, as
/// relative `/`-separated paths — `git ls-files -z --cached --others
/// --exclude-standard`, minus what the index still names after a plain `rm`.
///
/// **`--exclude-standard` is the whole point.** `.gitignore`,
/// `.git/info/exclude` and the global excludes name exactly the paths a
/// corpus reader has no business entering — a build output directory, a
/// virtual environment, a cache of downloaded media — and git already reads
/// all three to answer this question. A caller re-deriving the same answer
/// with its own directory walk either pays to read every byte of whatever
/// those directories hold, or reinvents the three-file precedence one bug at
/// a time.
///
/// **`--cached` lists the index, not the disk.** A tracked file removed with
/// a plain `rm`, never `git rm`, is still a cached entry, and reading it
/// back through this function alone would say it exists; a scope naming it
/// would then read alive on a file that is gone, the opposite of what
/// ADR-3094538d831e promises for a deletion `git status` already sees. A
/// second call, `ls-files -z --deleted`, names exactly the cached entries
/// gone from the worktree, and its answer is subtracted from the first —
/// one more process, at the same `-z` contract, not one per file.
///
/// **A directory carrying its own `.git` is excluded, and the exclusion
/// checks the path itself and not only its ancestors.** Measured directly
/// against a real clone, a real `git worktree add` and a real submodule:
/// `ls-files --others` already reduces every one of them to a single entry —
/// the directory's own name for a clone or a worktree, the gitlink path
/// itself for a submodule — the same collapse `git status` performs by
/// default. What it does not collapse is a *dangling* gitfile, one whose
/// `gitdir:` no longer resolves to a real git directory; that one entry (or,
/// for a submodule's own gitlink, that one already-collapsed entry) is what
/// [`exclude_nested_checkouts`] filters out, restored to the boundary the
/// original `std::fs::read_dir` walk this replaces drew by skipping the
/// directory outright rather than reporting it as one entry
/// (TASK-0e5a00f98cfe): a worktree or a submodule placed anywhere under here
/// costs nothing in the list, not one entry and not everything inside it.
///
/// **A directory neither tracked nor ignored is still skipped by name.** The
/// walk this replaces never read `target/` or `node_modules/` regardless of
/// `.gitignore`, and a repository that generated one of them before writing
/// the rule that ignores it must not pay for a full read of it just because
/// this now asks git instead of the filesystem. Kept here for parity, not
/// because `.gitignore` is expected to be wrong.
///
/// **`None` when git cannot answer** — no repository here, the command
/// failed, or git answered with nothing at all. The last case matters on its
/// own: run from inside a directory a *different* repository ignores whole
/// (a corpus nested under a path the enclosing tree's `.gitignore` names),
/// `ls-files` answers empty with exit 0 — indistinguishable, by exit code
/// alone, from a tree that truly holds nothing. Treating that answer as
/// `Some(vec![])` was reading "git does not know" as "there is nothing here";
/// treating it as `None` instead falls back to the same walk this function
/// always ran when it cannot ask git at all, and a repository that really is
/// empty gets the same empty answer from both paths.
///
/// **What the count sets aside is returned beside it**, in
/// [`WorktreeFiles::set_aside`]: the paths git listed that the filters above
/// dropped. A dead scope's walk of the disk (ADR-3abc4b33153f) needs exactly
/// that to tell a file git ignores from one git listed and this count did not
/// keep, and it is already in hand here, at no process of its own.
///
/// **This is the only caller of `git ls-files`, and it has to stay the only
/// one.** [`PLUMBING`] lets `ls-files` through with any arguments, but
/// ADR-db587ad54269 (proposed, amending ADR-9307e5d214a7) admits it restricted
/// to the two invocations made here (the listing and `--deleted`); a second
/// caller, or a different set of arguments, is a change to that decision and
/// not to this file.
pub fn worktree_files(cwd: &Path) -> Option<WorktreeFiles> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let out = output(cwd, &args).ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = paths_of(&out.stdout);
    if raw.is_empty() {
        return None;
    }

    let deleted = output(cwd, &["ls-files", "-z", "--deleted"]).ok()?;
    if !deleted.status.success() {
        return None;
    }
    let deleted: HashSet<String> = paths_of(&deleted.stdout).into_iter().collect();
    let raw: Vec<String> = raw.into_iter().filter(|p| !deleted.contains(p)).collect();

    let (counted, set_aside) = exclude_nested_checkouts(cwd, raw);
    Some(WorktreeFiles {
        counted,
        set_aside: set_aside.into_iter().collect(),
        deleted,
    })
}

/// Those of `paths` whose working copy differs from the blob HEAD records for
/// them. A path HEAD does not carry is untracked and is never in the answer.
///
/// **Two processes, whatever `paths` holds** (ADR-cc65f1388a71): one
/// `cat-file --batch-check` answers what HEAD records for every path, one
/// `hash-object --stdin-paths` what the working copy would record, and the two
/// are compared here. Both are plumbing ADR-9307e5d214a7 admits, where
/// `diff-index` is not on its list. `hash-object` reads a path through the
/// filters git would commit it through, so a checkout converting line endings
/// compares as git would.
///
/// Alignment is positional, on the rule [`preload_at`] states: `--batch-check`
/// answers exactly one line per input line, in order, a path it cannot resolve
/// included.
pub fn differing_from_head(cwd: &Path, paths: &[String]) -> Result<Vec<String>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = String::new();
    for p in paths {
        input.push_str("HEAD:");
        input.push_str(p);
        input.push('\n');
    }
    let args = ["cat-file", "--batch-check"];
    let out = output_with_stdin(cwd, &args, input.as_bytes())?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let answers = String::from_utf8_lossy(&out.stdout);
    let recorded: Vec<Option<&str>> = answers
        .lines()
        .map(|l| {
            let mut parts = l.split(' ');
            match (parts.next(), parts.next()) {
                (Some(oid), Some("blob")) => Some(oid),
                _ => None,
            }
        })
        .collect();
    assert_eq!(
        recorded.len(),
        paths.len(),
        "cat-file --batch-check answers one line per input line"
    );

    let tracked: Vec<(&String, &str)> = paths
        .iter()
        .zip(&recorded)
        .filter_map(|(p, oid)| oid.map(|oid| (p, oid)))
        .collect();
    if tracked.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = String::new();
    for (p, _) in &tracked {
        input.push_str(p);
        input.push('\n');
    }
    let args = ["hash-object", "--stdin-paths"];
    let out = output_with_stdin(cwd, &args, input.as_bytes())?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let hashed = String::from_utf8_lossy(&out.stdout);
    let hashed: Vec<&str> = hashed.lines().collect();
    assert_eq!(
        hashed.len(),
        tracked.len(),
        "hash-object --stdin-paths answers one line per path"
    );
    Ok(tracked
        .iter()
        .zip(hashed)
        .filter(|((_, head), now)| head != now)
        .map(|((p, _), _)| (*p).clone())
        .collect())
}

/// The answer of [`worktree_files`].
pub struct WorktreeFiles {
    /// The files git counts as this work tree, which a scope is confronted
    /// with.
    pub counted: Vec<String>,
    /// The paths git listed, tracked or untracked and not ignored, that
    /// `counted` leaves out: a nested checkout, an entry that is a directory
    /// on disk (a gitlink, a link to a directory), anything under `target` or
    /// `node_modules`. None of them is a file git ignores.
    pub set_aside: HashSet<String>,
    /// The tracked paths whose working copy is gone, which `counted` leaves
    /// out. Already in hand from the second listing, at no process of its own:
    /// `verify` counts a deletion as a change (ADR-c621cb9c6739).
    pub deleted: HashSet<String>,
}

/// Splits a `-z` stream into relative paths, dropping the trailing empty
/// record the final NUL leaves behind.
fn paths_of(stdout: &[u8]) -> Vec<String> {
    stdout
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

/// Drops every path that sits under a directory carrying its own `.git`
/// entry, that is itself one, or that is itself a directory on disk with no
/// `.git` at all. The first two catch a clone, a worktree or an initialized
/// submodule; the third catches a submodule a plain `git clone` never
/// initialized — the state of an ordinary CI checkout — where `vendor/sub/`
/// is an empty directory with nothing inside it for a `.git`-existence check
/// to find, yet `ls-files` still lists the gitlink as if it were a file. A
/// path `ls-files` reports that resolves to a directory on disk is always one
/// of these four cases, never a plain file.
///
/// Checked from the root down so the shallowest nested checkout is the one
/// that decides, and every path a name in `target` or `node_modules` touches
/// is dropped the same way the filesystem walk always skipped them.
///
/// One `is_dir()` call per file, plus one `exists()` call per distinct
/// prefix, memoized: the full path is itself one of those prefixes, so a
/// corpus with thousands of files pays for the files themselves as well as
/// the directories above them, not only the directories.
///
/// Returns the paths kept, then the paths dropped.
fn exclude_nested_checkouts(cwd: &Path, raw: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut has_git: HashMap<String, bool> = HashMap::new();
    raw.into_iter().partition(|path| {
        if path
            .split('/')
            .any(|segment| segment == "target" || segment == "node_modules")
        {
            return false;
        }
        if cwd.join(path).is_dir() {
            return false;
        }
        let mut prefix = String::new();
        for segment in path.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(segment);
            let nested = *has_git
                .entry(prefix.clone())
                .or_insert_with(|| cwd.join(&prefix).join(".git").exists());
            if nested {
                return false;
            }
        }
        true
    })
}

/// The environment git runs under when ank reads a remote nobody is at a
/// terminal for: git asks nothing on its own behalf, and neither does Git
/// Credential Manager.
///
/// **The watcher's too, written twice and held equal by a test**
/// (TASK-d0f572625502). `ank-daemon` may not link this crate, so its
/// `fetch::NO_PROMPT` carries the same pairs, and `tests/watch_remote.rs`
/// compares the environment both gits were given, read out of a credential
/// helper each one ran.
pub const NO_PROMPT: [(&str, &str); 2] =
    [("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never")];

/// Every tag `repository` holds, by name, peeled tags excluded (`--refs`).
///
/// The one read `update` makes (ADR-35a57bfe4cde), and the only `ls-remote` in
/// the tool that names a repository rather than `origin`: what it asks about is
/// where releases are published, not the corpus this clone coordinates through.
/// [`NO_PROMPT`] because a verb that asks nothing must not let git ask for
/// credentials on its behalf; a repository that wants them is unreachable.
///
/// The error carries the repository and the command, so the refusal names what
/// was asked.
pub fn tags_of(cwd: &Path, repository: &str) -> Result<Vec<String>> {
    let args = ["ls-remote", "--tags", "--refs", repository];
    debug_assert!(PLUMBING.contains(&args[0]));
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .envs(NO_PROMPT)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                env_missing()
            } else {
                CliError::new(
                    ExitCode::Environment,
                    format!("git {}: {e}", args.join(" ")),
                )
            }
        })?;
    if !out.status.success() {
        // The first line is git's reason; what follows is advice about access
        // rights that the hint below replaces with the command itself.
        let stderr = String::from_utf8_lossy(&out.stderr);
        let reason = stderr
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("")
            .trim();
        return Err(CliError::new(
            ExitCode::Environment,
            format!("the releases of {repository} could not be read: {reason}"),
        )
        .with_hint(format!("git {}", args.join(" "))));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .filter_map(|l| l.trim_end().split_once('\t'))
        .filter_map(|(_, name)| name.strip_prefix("refs/tags/"))
        .map(str::to_string)
        .collect())
}

/// Brings the remote's view of one `refs/ank/*` ref into this clone.
///
/// `claim` runs it before deciding, so a task held in another clone is refused
/// with the holder named rather than taken and then rolled back. The push is
/// still what arbitrates — this only closes the common case politely. A reader
/// of a detached proof runs it for the other reason: the record it wants was
/// written by a pipeline, in no clone at all (ADR-493471d64ba0).
///
/// Failure is not an error to the caller: an unreachable remote means the
/// answer is the local one, and the push that follows is where that gets said.
/// Read for its exit code alone, never parsed.
pub fn fetch_ref(cwd: &Path, remote: &str, refname: &str) -> Result<bool> {
    let spec = format!("+{refname}:{refname}");
    fetch_refs(cwd, remote, &[spec.as_str()])
}

/// [`fetch_ref`] with the refspecs given whole, so a negative one can stand
/// beside them: refspecs on the command line replace the configured ones, and
/// with them the `^refs/ank/claims/*` origin carries once `ank` takes the
/// claims (ADR-b6fe84504ff2). Read for its exit code alone.
pub fn fetch_refs(cwd: &Path, remote: &str, specs: &[&str]) -> Result<bool> {
    let mut args = vec!["fetch", "--quiet", remote];
    args.extend_from_slice(specs);
    let out = output(cwd, &args)?;
    Ok(out.status.success())
}

/// Memo for [`version`], keyed on nothing: the installed git is one binary for
/// the life of the process, and its version is the one question here that is
/// not about a directory.
///
/// **The answer is remembered, the refusal is not.** A version that parsed is a
/// fact; a git that could not be run is a state the caller is about to report
/// with the command that fixes it, and caching it would only spare a process
/// nobody reaches twice.
static VERSION: OnceLock<Mutex<Option<(u32, u32)>>> = OnceLock::new();

/// The installed version, as `(major, minor)`.
///
/// Asked once per process (TASK-5690eae1e008). [`ensure_usable`] is the gate
/// every coordinating verb passes, and [`usable_here`] is the probe every
/// reader makes — `status` alone reached it three times, each spawning a
/// process to be told the same number, which costs about 25ms apiece on a
/// Windows runner against 2-3ms on Linux.
///
/// Across invocations too (ADR-f51124ed593d): [`kept::version`] answers from
/// `<git dir>/ank/git-cache` while the git `PATH` resolves to is the file it
/// was asked of, so `cwd` names the repository whose cache is read.
pub fn version(cwd: &Path) -> Result<(u32, u32)> {
    let memo = VERSION.get_or_init(|| Mutex::new(None));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = *seen {
            return Ok(hit);
        }
    }
    let kept = kept::Cache::at(cwd);
    if let Some(hit) = kept.as_ref().and_then(kept::Cache::version) {
        if let Ok(mut seen) = memo.lock() {
            *seen = Some(hit);
        }
        return Ok(hit);
    }
    let out = Command::new("git").arg("--version").output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            env_missing()
        } else {
            CliError::new(ExitCode::Environment, format!("git --version: {e}"))
        }
    })?;
    let text = String::from_utf8_lossy(&out.stdout);
    let found = parse_version(&text).ok_or_else(|| {
        CliError::new(
            ExitCode::Environment,
            format!("unreadable git version: {}", text.trim()),
        )
        .with_hint(INSTALL_URL)
    })?;
    if let Some(kept) = kept {
        kept.keep_version(found);
    }
    if let Ok(mut seen) = memo.lock() {
        *seen = Some(found);
    }
    Ok(found)
}

/// `git version 2.43.0.windows.1` -> `(2, 43)`. Tolerates distribution
/// suffixes, which vary between platforms.
pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let rest = text.split_whitespace().find(|w| {
        w.chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
            && w.contains('.')
    })?;
    let mut parts = rest.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

pub fn check_version(found: (u32, u32)) -> Result<()> {
    if found < MIN_VERSION {
        return Err(CliError::new(
            ExitCode::Environment,
            format!(
                "git {}.{} too old, {}.{} required for SSH signing",
                found.0, found.1, MIN_VERSION.0, MIN_VERSION.1
            ),
        )
        .with_hint(INSTALL_URL));
    }
    Ok(())
}

/// Root of the work tree containing `cwd`.
///
/// One of the three answers [`dirs`] reads in a single process
/// (TASK-5690eae1e008), and therefore asked once per directory however many
/// callers want it: this is the second half of [`ensure_usable`], and every
/// reader with half an answer to choose runs the [`usable_here`] probe.
///
/// A repository with no work tree — a bare one — is *not inside a repository*
/// as far as this is concerned, which is what it always answered: `rev-parse
/// --show-toplevel` refuses there, and the message and the hint are unchanged.
pub fn toplevel(cwd: &Path) -> Result<PathBuf> {
    dirs(cwd)?.and_then(|d| d.top).ok_or_else(|| {
        CliError::new(
            ExitCode::Environment,
            format!("{} is not inside a git repository", cwd.display()),
        )
        .with_hint("git init")
    })
}

/// Checks the whole git environment: presence, version, and repository.
///
/// This is the gate a **coordinating** verb passes through — `claim`, `log`,
/// `done`, `release`, `close`, `accept`, `attest`, `init` — and it is called per
/// verb, never at startup (ADR-9307e5d214a7). It does two things, and both are
/// load-bearing: a repository alone is not enough, because the 2.34 floor is
/// what SSH signing needs, so a gate that only resolved the toplevel would let
/// an old git through to `accept`.
pub fn ensure_usable(cwd: &Path) -> Result<PathBuf> {
    check_version(version(cwd)?)?;
    toplevel(cwd)
}

/// The work tree, refused by name when a verb needs git there.
///
/// `done` and `attest` reach the code through the work tree, not through the
/// corpus (ADR-9e56318631f3): a `commit:` proof is looked up there and the
/// scope hash is taken there. Where the two roots are one directory this is
/// [`ensure_usable`] and nothing more. Where they are not, the refusal has to
/// say *which* root is the problem, because "not inside a git repository" about
/// a corpus that plainly is one is the kind of message that sends a reader to
/// look in the wrong place.
pub fn ensure_worktree_usable(repo: &crate::repo::Repo) -> Result<PathBuf> {
    if repo.worktree == repo.corpus {
        return ensure_usable(&repo.corpus);
    }
    ensure_usable(&repo.worktree).map_err(|e| {
        if e.code != ExitCode::Environment {
            return e;
        }
        CliError::new(
            ExitCode::Environment,
            format!(
                "the work tree {} is not inside a git repository, and the corpus is not a substitute for it",
                repo.worktree.display()
            ),
        )
        .with_hint("git init in the work tree, or drop --worktree to anchor the corpus to itself")
    })
}

/// Whether a coordinating operation could run here: git present, recent enough,
/// and a repository around `cwd`.
///
/// Never an error, and that is the whole difference with [`ensure_usable`]. The
/// verbs that coordinate call `ensure_usable` and exit 9 naming the command to
/// run; the readers call this to choose which half of their answer they can
/// produce. A probe that could refuse would put the startup gate back one level
/// down, which is the defect ADR-9307e5d214a7 exists to remove.
pub fn usable_here(cwd: &Path) -> bool {
    ensure_usable(cwd).is_ok()
}

/// The **common** git directory of the repository containing `cwd`, absolute,
/// or `None` when `cwd` is not inside a repository at all.
///
/// The common directory and not the toplevel, and the difference is the whole
/// point: a linked worktree has a toplevel of its own and shares `refs/` with
/// the checkout that made it, so comparing toplevels would report two worktrees
/// of one repository as two repositories. The question being asked is where a
/// claim ref lands (§7), and that is the common directory.
///
/// `--path-format=absolute` rather than canonicalising the answer ourselves:
/// `--git-common-dir` is relative when git is run from the repository root, and
/// two paths compared without agreeing on that are two strings that differ for
/// no reason. It has existed since git 2.31 and [`MIN_VERSION`] is 2.34.
///
/// Never an error. Every caller is asking a question whose answer may legibly
/// be "there is no repository here", and a failure to run git is that answer
/// too — this is used to decide whether to say something extra, never to
/// refuse.
pub fn common_dir(cwd: &Path) -> Option<PathBuf> {
    dirs(cwd).ok().flatten().map(|d| d.common)
}

/// The git directory of the **worktree** `cwd` sits in — `.git` for a nominal
/// checkout, `.git/worktrees/<name>` for a linked one — absolute, or `None`
/// outside a repository.
///
/// The counterpart of [`common_dir`] and asked in the same process: it is where
/// per-worktree state belongs, and the per-worktree distinction is the whole
/// point. `HEAD` is per-worktree, so anything derived from `HEAD` — the root
/// commit [`crate::repo::identity`] keys a corpus on, for one — is per-worktree
/// too, and remembering it beside `refs/` would let a worktree checked out on an
/// unrelated root answer for its neighbour.
pub fn git_dir(cwd: &Path) -> Option<PathBuf> {
    dirs(cwd).ok().flatten().map(|d| d.git)
}

/// Everything a reader asks about *where* the repository around a directory is.
#[derive(Debug, Clone)]
struct Dirs {
    /// The git directory of this **worktree** — `.git` for a nominal checkout,
    /// `.git/worktrees/<name>` for a linked one.
    git: PathBuf,
    /// The git directory shared by every worktree, which is where `refs/` is.
    common: PathBuf,
    /// The root of the work tree, and `None` for a bare repository, which has
    /// none.
    top: Option<PathBuf>,
}

/// Memo for [`dirs`], keyed on the directory asked about. Successes only, for
/// the reason [`VERSION`] gives — and here with a second one: "no repository"
/// is an answer a caller may be about to change, `init` being the whole point
/// of asking.
type DirsMemo = OnceLock<Mutex<HashMap<PathBuf, Dirs>>>;
static DIRS: DirsMemo = OnceLock::new();

/// The three paths, in **one process for all of them** (TASK-5690eae1e008).
///
/// `status --json` used to ask two of these three questions twice each, one
/// process apiece, which is about 25ms each on a Windows runner against 2-3ms
/// on Linux. They are one question — where is this repository — and they are
/// asked here as one.
///
/// **Read line by line and not on the exit code**, because a bare repository
/// answers both of the first two and then refuses the third: `rev-parse`
/// processes its options left to right and prints each answer as it reaches it,
/// so the two directories are on standard output *and* the status is 128. Lines
/// present is therefore the reading, and their order is the contract — the same
/// one every other use of `rev-parse` here rests on.
///
/// `--path-format=absolute` rather than canonicalising afterwards, for the
/// reason [`common_dir`] gives: a relative answer compared against an absolute
/// one is two strings that differ for no reason.
///
/// `Ok(None)` is "no repository here", which is a legitimate answer for every
/// caller. The error is reserved for a git that could not be run at all, so that
/// [`toplevel`] goes on distinguishing a missing binary from a missing
/// repository.
fn dirs(cwd: &Path) -> Result<Option<Dirs>> {
    let memo = DIRS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(cwd) {
            return Ok(Some(hit.clone()));
        }
    }
    let kept = kept::Cache::at(cwd);
    if let Some(hit) = kept.as_ref().and_then(kept::Cache::dirs) {
        if let Ok(mut seen) = memo.lock() {
            seen.insert(cwd.to_path_buf(), hit.clone());
        }
        return Ok(Some(hit));
    }
    let out = output(
        cwd,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-dir",
            "--git-common-dir",
            "--show-toplevel",
        ],
    )?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let (Some(git), Some(common)) = (lines.next(), lines.next()) else {
        return Ok(None);
    };
    let answer = Dirs {
        git: PathBuf::from(git),
        common: PathBuf::from(common),
        top: lines.next().map(PathBuf::from),
    };
    if let Some(kept) = kept {
        kept.keep_dirs(&answer);
    }
    if let Ok(mut seen) = memo.lock() {
        seen.insert(cwd.to_path_buf(), answer.clone());
    }
    Ok(Some(answer))
}

/// Git's two stable answers, kept across invocations (ADR-f51124ed593d,
/// TASK-032a158c2010): the version of the git binary and the repository's
/// directories, which every read verb asked git for on every invocation, two
/// processes whose answers only change when the binary or the layout does.
///
/// **Where it lives**: `<git dir>/ank/git-cache`, beside `ank/identity`, in the
/// git directory of the worktree, found by the same walk up from the working
/// directory that builds the key. Per repository, so the first verb in each
/// pays `git --version` once; no variable moves it, and a test repository
/// holds its own.
///
/// **What keys it.** The version, on the file `PATH` resolves `git` to: its
/// path, inode, size and mtime. The directories, on the canonical working
/// directory, the `.git` found walking up from it and its stat, the `config`
/// and `commondir` beside a `.git` directory, and for a worktree's `.git` file
/// its text and the `gitdir`, `commondir` and `config.worktree` files of the
/// administrative directory it names, with the common `config`. An answer is
/// kept only when git's git directory is the one the walk found, so a layout
/// the walk misreads is asked every time rather than answered wrongly.
///
/// **Never while git is told where to look**: with any of
/// [`ank_contract::env::GIT_LOCATION`] set it is neither read nor written.
///
/// **Never an error.** A file that cannot be read, or reads as anything but
/// what this writes, is ignored and rewritten; one that cannot be written is
/// left as it is. Either way git is asked, as it was before the cache.
mod kept {
    use super::Dirs;
    use std::fs;
    use std::path::{Path, PathBuf};

    const FILE: &str = "git-cache";
    const HEADER: &str = "ank git cache 1";
    /// Separates the fields of a key; a path carrying it is never kept.
    const UNIT: char = '\u{1f}';
    /// The directories asked from this many working directories are kept per
    /// file, the most recent last.
    const DIRS_KEPT: usize = 32;

    pub(super) struct Cache {
        /// `<git dir>/ank/git-cache`.
        file: PathBuf,
        /// The directories' key, its first field the working directory.
        dirs_key: String,
        /// The git directory git must answer for the answer to be kept.
        git_dir: PathBuf,
    }

    fn allowed() -> bool {
        ank_contract::env::GIT_LOCATION
            .iter()
            .all(|v| std::env::var_os(v).is_none())
    }

    /// A path as a key field, or `None` when it could be mistaken for the
    /// separators.
    fn field(p: &Path) -> Option<String> {
        let s = p.to_str()?;
        (!s.contains(['\t', '\n', '\r', UNIT])).then(|| s.to_string())
    }

    /// What says a file was replaced or changed: inode, size and mtime where
    /// there are inodes; size, mtime and creation time on Windows. `-` for a
    /// file that is not there, which is a state too.
    fn stamp(p: &Path) -> String {
        let Ok(m) = fs::metadata(p) else {
            return "-".to_string();
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            format!(
                "{}:{}:{}:{}.{}",
                m.dev(),
                m.ino(),
                m.size(),
                m.mtime(),
                m.mtime_nsec()
            )
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            format!(
                "{}:{}:{}",
                m.file_size(),
                m.last_write_time(),
                m.creation_time()
            )
        }
        #[cfg(not(any(unix, windows)))]
        {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}:{t}", m.len())
        }
    }

    /// Which directory a `.git` directory is, and not when it last changed:
    /// git touches its mtime at every commit, which is no change of layout.
    /// Replaced, it is another inode; on Windows, another creation time, and
    /// its `config` is in the key beside it.
    fn identity(m: &fs::Metadata) -> String {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            format!("{}:{}", m.dev(), m.ino())
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            m.creation_time().to_string()
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = m;
            String::new()
        }
    }

    /// A small file's text in a key, `-` when absent.
    fn content(p: &Path) -> Option<String> {
        match fs::read_to_string(p) {
            Ok(t) if t.len() <= 4096 => {
                let t = t.trim();
                (!t.contains(['\t', '\n', '\r', UNIT])).then(|| t.to_string())
            }
            Ok(_) => None,
            Err(_) => Some("-".to_string()),
        }
    }

    impl Cache {
        /// The cache of the repository around `cwd`, or `None` when it must not
        /// be used: a git location variable set, no `.git` above `cwd`, or a
        /// path the key cannot carry.
        pub(super) fn at(cwd: &Path) -> Option<Cache> {
            if !allowed() {
                return None;
            }
            let cwd = fs::canonicalize(cwd).ok()?;
            let dotgit = cwd
                .ancestors()
                .map(|d| d.join(".git"))
                .find(|p| fs::symlink_metadata(p).is_ok())?;
            let meta = fs::metadata(&dotgit).ok()?;
            let mut key = vec![field(&cwd)?, field(&dotgit)?];
            let admin = if meta.is_dir() {
                key.push("d".to_string());
                key.push(identity(&meta));
                key.push(stamp(&dotgit.join("config")));
                key.push(stamp(&dotgit.join("commondir")));
                dotgit.clone()
            } else {
                let text = content(&dotgit)?;
                let named = PathBuf::from(text.strip_prefix("gitdir:")?.trim());
                let admin = if named.is_absolute() {
                    named
                } else {
                    dotgit.parent()?.join(named)
                };
                let commondir = content(&admin.join("commondir"))?;
                let common = if commondir == "-" {
                    admin.clone()
                } else {
                    admin.join(&commondir)
                };
                key.push("f".to_string());
                key.push(stamp(&dotgit));
                key.push(text);
                key.push(stamp(&admin.join("gitdir")));
                key.push(stamp(&admin.join("commondir")));
                key.push(commondir);
                key.push(stamp(&admin.join("config.worktree")));
                key.push(stamp(&common.join("config")));
                admin
            };
            Some(Cache {
                file: admin.join("ank").join(FILE),
                dirs_key: key.join(&UNIT.to_string()),
                git_dir: admin,
            })
        }

        /// The lines this file holds, the header excluded; none for a file that
        /// is absent, unreadable or not one this wrote.
        fn lines(&self) -> Vec<String> {
            let Ok(text) = fs::read_to_string(&self.file) else {
                return Vec::new();
            };
            let mut lines = text.lines();
            if lines.next() != Some(HEADER) {
                return Vec::new();
            }
            lines.map(str::to_string).collect()
        }

        pub(super) fn version(&self) -> Option<(u32, u32)> {
            let key = version_key()?;
            self.lines().iter().find_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                match f.as_slice() {
                    ["version", k, v] if *k == key => {
                        let (major, minor) = v.split_once('.')?;
                        Some((major.parse().ok()?, minor.parse().ok()?))
                    }
                    _ => None,
                }
            })
        }

        pub(super) fn dirs(&self) -> Option<Dirs> {
            self.lines().iter().find_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                match f.as_slice() {
                    ["dirs", k, git, common, top] if *k == self.dirs_key => {
                        let (git, common) = (PathBuf::from(git), PathBuf::from(common));
                        if !git.is_absolute() || !common.is_absolute() {
                            return None;
                        }
                        Some(Dirs {
                            git,
                            common,
                            top: (!top.is_empty()).then(|| PathBuf::from(top)),
                        })
                    }
                    _ => None,
                }
            })
        }

        pub(super) fn keep_version(&self, found: (u32, u32)) {
            let Some(key) = version_key() else {
                return;
            };
            let mut lines: Vec<String> = self
                .lines()
                .into_iter()
                .filter(|l| l.starts_with("dirs\t"))
                .collect();
            lines.insert(0, format!("version\t{key}\t{}.{}", found.0, found.1));
            self.write(&lines);
        }

        pub(super) fn keep_dirs(&self, answer: &Dirs) {
            // Only an answer about the git directory the walk found: anything
            // else is a layout this key does not describe.
            let same = |a: &Path, b: &Path| match (fs::canonicalize(a), fs::canonicalize(b)) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            };
            if !same(&answer.git, &self.git_dir) {
                return;
            }
            let (Some(git), Some(common)) = (field(&answer.git), field(&answer.common)) else {
                return;
            };
            let top = match &answer.top {
                Some(t) => match field(t) {
                    Some(t) => t,
                    None => return,
                },
                None => String::new(),
            };
            let cwd = self.dirs_key.split(UNIT).next().unwrap_or_default();
            let mut version = Vec::new();
            let mut dirs = Vec::new();
            for l in self.lines() {
                if l.starts_with("version\t") {
                    version.push(l);
                } else if let Some(rest) = l.strip_prefix("dirs\t") {
                    if rest.split(UNIT).next() != Some(cwd) {
                        dirs.push(l);
                    }
                }
            }
            dirs.push(format!("dirs\t{}\t{git}\t{common}\t{top}", self.dirs_key));
            let skip = dirs.len().saturating_sub(DIRS_KEPT);
            version.extend(dirs.into_iter().skip(skip));
            self.write(&version);
        }

        /// The whole file, through a file of this process renamed into place,
        /// so a reader never meets half of it. A failure leaves the file as
        /// it was and says nothing: the next verb asks git again.
        fn write(&self, lines: &[String]) {
            let Some(dir) = self.file.parent() else {
                return;
            };
            if fs::create_dir_all(dir).is_err() {
                return;
            }
            let mut body = format!("{HEADER}\n");
            for l in lines {
                body.push_str(l);
                body.push('\n');
            }
            let tmp = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
            if fs::write(&tmp, body).is_err() || fs::rename(&tmp, &self.file).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    /// The file `Command::new("git")` runs, as std resolves it, or `None`
    /// when that cannot be told without asking: no `PATH`, or a relative
    /// directory searched before git is found.
    fn git_binary() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            // std looks beside the running executable before PATH.
            let beside = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|d| d.join("git.exe")));
            if let Some(b) = beside.filter(|b| b.is_file()) {
                return Some(b);
            }
        }
        let path = std::env::var_os(ank_contract::env::PATH)?;
        for dir in std::env::split_paths(&path) {
            if !dir.is_absolute() {
                return None;
            }
            let cand = dir.join(if cfg!(windows) { "git.exe" } else { "git" });
            let Ok(m) = fs::metadata(&cand) else {
                continue;
            };
            #[cfg(unix)]
            let runnable = {
                use std::os::unix::fs::PermissionsExt;
                m.is_file() && m.permissions().mode() & 0o111 != 0
            };
            #[cfg(not(unix))]
            let runnable = m.is_file();
            if runnable {
                return Some(cand);
            }
        }
        None
    }

    fn version_key() -> Option<String> {
        let bin = git_binary()?;
        Some(format!("{}{UNIT}{}", field(&bin)?, stamp(&bin)))
    }
}

/// Whether the resolved corpus and the working directory sit in two different
/// git repositories (TASK-2f01baf94632).
///
/// `discover` walks parents until it finds a `.ank/`, and its stopping
/// condition is the filesystem root — it never consults `.git` and never stops
/// at a repository boundary. From `outer/inner/src` with no `inner/.ank/`, the
/// walk reaches `outer/.ank/` and the verb runs there. Measured: a `claim` made
/// from `inner/src` writes `refs/ank/claims/<id>` into `outer/.git`, and
/// `inner/.git` — the repository holding the code being changed — ends with no
/// ank ref at all. The coordination plane and the code part company, and
/// nothing says so.
///
/// Pure on purpose, like [`resolve_default_branch`]: the two sources are passed
/// in rather than read here, so every combination is testable without building
/// two repositories on disk.
pub fn crosses_repository(here: Option<&Path>, root: Option<&Path>) -> bool {
    match (here, root) {
        // Two repositories, and the claim plane is in the one the caller is not
        // standing in.
        (Some(a), Some(b)) => a != b,
        // No repository here, and one where the corpus was found. Worth saying
        // for the same reason: the refs are somewhere the caller is not.
        (None, Some(_)) => true,
        // The corpus is in no repository at all. This used to be unreachable —
        // `ensure_usable` refused at startup before any caller got here — and
        // git being required per verb makes it ordinary (ADR-9307e5d214a7). It
        // is still not a crossing: there is no second plane for the refs to
        // land in, so there is nothing to warn about being on the wrong side
        // of. `check` is what reports the state, in the one line saying the
        // coordination half was skipped.
        (_, None) => false,
    }
}

// ---------------------------------------------------------------------------
// Refs, branches, reachability (§7, §12)
// ---------------------------------------------------------------------------

const HEADS_PREFIX: &str = "refs/heads/";
const ANK_NAMESPACE: &str = "refs/ank/";

/// The same namespace as a glob, which is what `ls-remote` matches against.
///
/// `for-each-ref` takes a prefix and `ls-remote` takes a pattern, so the two
/// spellings differ by a star and mean one thing. Stated once here rather than
/// written out at each call site: a namespace typed twice is a namespace that
/// can be typed differently twice (ADR-85e6f9e1ba1e names `refs/ank/*` as the
/// project's, and this is where that name lives).
pub const ANK_NAMESPACE_PATTERN: &str = "refs/ank/*";
const ORIGIN_HEAD: &str = "refs/remotes/origin/HEAD";
const ORIGIN_PREFIX: &str = "refs/remotes/origin/";

/// Where the watcher mirrors the remote's `refs/ank/claims/*`, when somebody is
/// running one (ADR-4b45f344344f).
///
/// **A mirror, and never the plane itself.** `refs/ank/claims/<id>` is where a
/// claim of this clone lives, so a background process writing there would be
/// rewriting the coordination plane under whoever is working in the tree. The
/// watcher writes here instead, and `status` is the only verb that reads it:
/// nothing claims against it, nothing prunes it, and a corpus no watcher has
/// ever touched carries none of it -- which is what makes the watcher's absence
/// the normal mode rather than a degraded one.
///
/// `refs/ank/watch/<remote>/claims/<id>`, so the tail is reached by stripping
/// the prefix and then the one segment naming the remote.
const WATCH_PREFIX: &str = "refs/ank/watch/";

/// The namespaces of `refs/ank/*` whose records a reader can ask for, as a set.
///
/// **The cost is named at the call site** (ADR-f3d1dea65d84): a caller says
/// which questions it asks, and [`ank_records`] moves the records of those
/// namespaces and no others. `find` asks who holds what and pays for claims;
/// it used to pay for every proof record the repository carried as well, which
/// on this corpus was 3.3 MB of YAML nobody read (TASK-dd3ab6cb2dcc). A ref in
/// no namespace here -- a remote-check record, a proof the watcher mirrored --
/// is moved for nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Namespaces(u8);

impl Namespaces {
    const NONE: Namespaces = Namespaces(0);
    /// `refs/ank/claims/<id>`: who holds a task, or finished it.
    pub const CLAIMS: Namespaces = Namespaces(1);
    /// `refs/ank/proof/<id>`: what was attested outside the file (ADR-493471d64ba0).
    pub const PROOF: Namespaces = Namespaces(2);
    /// `refs/ank/watch/<remote>/claims/<id>`: who the remote last said held it.
    pub const MIRROR_CLAIMS: Namespaces = Namespaces(4);

    /// The namespace a ref is in, with the tail naming its task, or `None` for
    /// a ref no reader asks about.
    pub fn of(name: &str) -> Option<(Namespaces, &str)> {
        if let Some(rest) = name.strip_prefix(crate::claim::CLAIMS_PREFIX) {
            return Some((Namespaces::CLAIMS, rest));
        }
        if let Some(rest) = name.strip_prefix(crate::claim::PROOF_PREFIX) {
            return Some((Namespaces::PROOF, rest));
        }
        let (_remote, rest) = name.strip_prefix(WATCH_PREFIX)?.split_once('/')?;
        Some((Namespaces::MIRROR_CLAIMS, rest.strip_prefix("claims/")?))
    }

    /// Whether every namespace of `other` is in this set.
    pub fn contains(self, other: Namespaces) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether `name` is a ref of one of these namespaces.
    fn holds(self, name: &str) -> bool {
        Namespaces::of(name).is_some_and(|(ns, _)| self.contains(ns))
    }

    fn without(self, other: Namespaces) -> Namespaces {
        Namespaces(self.0 & !other.0)
    }
}

impl std::ops::BitOr for Namespaces {
    type Output = Namespaces;
    fn bitor(self, other: Namespaces) -> Namespaces {
        Namespaces(self.0 | other.0)
    }
}

/// A ref of the `refs/ank/*` namespace and the object it points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnkRef {
    pub name: String,
    pub object: String,
}

/// Enumerates `refs/ank/*`, which is what pruning rests on — pruning without
/// enumeration is not implementable, and that gap predated the ADR that fixed
/// the plumbing list.
///
/// A repository carrying no ank ref yields an **empty list, never an error**:
/// that is the nominal state of a fresh repository, and maintenance has to be
/// able to run there.
pub fn ank_refs(cwd: &Path) -> Result<Vec<AnkRef>> {
    let memo = REFS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(cwd) {
            return Ok(hit.clone());
        }
    }
    // A tab separates the two fields: it cannot appear in a ref name, where a
    // space can be ambiguous to read back.
    let out = run(
        cwd,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)",
            ANK_NAMESPACE,
        ],
    )?;
    let mut refs = Vec::new();
    for line in out.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let (name, object) = line.split_once('\t').ok_or_else(|| {
            CliError::new(
                ExitCode::Environment,
                format!("unreadable for-each-ref output: {line}"),
            )
        })?;
        refs.push(AnkRef {
            name: name.to_string(),
            object: object.to_string(),
        });
    }
    if let Ok(mut seen) = memo.lock() {
        seen.insert(cwd.to_path_buf(), refs.clone());
    }
    Ok(refs)
}

/// Memo for [`ank_refs`] and [`ank_records`], keyed on the directory git was
/// run in and **dropped whole the moment this process writes a ref**.
///
/// The coordination plane is the one thing here that does move under a running
/// verb: `claim` writes the ref it just read, `release` and `close` delete one.
/// So this is not the "cannot change" memo the others are, and the key would be
/// wrong if it were left to say otherwise — ADR-f3d1dea65d84 puts it plainly, a
/// cache whose key is wrong makes the verb lie. What guards it is [`forget`],
/// called from [`output`] for every command that can move a ref, and it drops
/// every directory rather than the one named: a path spelled two ways is two
/// keys, and a stale claim record is not a thing to be clever about.
type Refs = OnceLock<Mutex<HashMap<PathBuf, Vec<AnkRef>>>>;
static REFS: Refs = OnceLock::new();
/// The records read so far, and the namespaces whose refs they cover in full.
type Records = OnceLock<Mutex<HashMap<PathBuf, (Namespaces, HashMap<String, String>)>>>;
static RECORDS: Records = OnceLock::new();

/// The commands after which the plane read above is no longer what the
/// repository holds.
///
/// `update-ref` is the write, in both directions — `claim` swaps, `release` and
/// `close` delete. `fetch` is the other one: level 1 brings a remote's claim
/// into this clone before deciding on it (§7), and the ref it lands on is one
/// this process may have already enumerated.
fn moves_refs(verb: &str) -> bool {
    matches!(verb, "update-ref" | "fetch")
}

/// Drops the remembered plane, for every directory at once.
fn forget() {
    if let Some(memo) = REFS.get() {
        if let Ok(mut seen) = memo.lock() {
            seen.clear();
        }
    }
    if let Some(memo) = RECORDS.get() {
        if let Ok(mut seen) = memo.lock() {
            seen.clear();
        }
    }
}

/// The refs of `refs/ank/*` and the record each one points at: **one
/// enumeration and one batch, however many callers want it**
/// (TASK-5690eae1e008).
///
/// Three readers ask this per invocation — `context::plane` for the whole
/// plane, `claim::on_task` for the task this identity is on, and
/// `claim::live_claims_where` for what everybody else holds — and each of them
/// walked the namespace itself and then asked `cat-file` per ref. That is one
/// process per ref per reader for a state that cannot differ between them
/// inside one process, and two walks are free to disagree about a ref they both
/// read, which is the defect the pairing removes rather than merely the cost.
///
/// A ref whose object git will not hand back is **absent from the map**, which
/// is what every caller already means by a record it could not read.
///
/// **Only the records of `wanted` are read, and only they are returned**
/// (TASK-dd3ab6cb2dcc). The enumeration stays whole, so every reader still sees
/// the one list of refs; the batch is fed the objects of the namespaces asked
/// for. The memo remembers which namespaces it has covered and a wider request
/// batches the difference alone, so a verb whose widest question comes first
/// -- `status`, claims and mirror before `claim::on_task` asks for claims --
/// still starts one `cat-file`.
pub fn ank_records(
    cwd: &Path,
    wanted: Namespaces,
) -> Result<(Vec<AnkRef>, HashMap<String, String>)> {
    let refs = ank_refs(cwd)?;
    let memo = RECORDS.get_or_init(|| Mutex::new(HashMap::new()));
    let (covered, mut records) = memo
        .lock()
        .ok()
        .and_then(|seen| seen.get(cwd).cloned())
        .unwrap_or((Namespaces::NONE, HashMap::new()));
    let missing = wanted.without(covered);
    if missing != Namespaces::NONE {
        let objects: Vec<String> = refs
            .iter()
            .filter(|r| missing.holds(&r.name) && !records.contains_key(&r.object))
            .map(|r| r.object.clone())
            .collect();
        records.extend(cat_file_batch(cwd, &objects).unwrap_or_default());
        if let Ok(mut seen) = memo.lock() {
            seen.insert(cwd.to_path_buf(), (covered | wanted, records.clone()));
        }
    }
    let asked: HashMap<String, String> = refs
        .iter()
        .filter(|r| wanted.holds(&r.name))
        .filter_map(|r| Some((r.object.clone(), records.get(&r.object)?.clone())))
        .collect();
    Ok((refs, asked))
}

/// `refs/ank/*`, `HEAD` and `origin/HEAD` read from git's ref files, in this
/// process, without git (ADR-f51124ed593d, TASK-b0f279b3de88).
///
/// Three questions a read verb asked git on every invocation, each a process:
/// the plane (`for-each-ref` over `refs/ank/`), the branch `HEAD` or
/// `origin/HEAD` designates (`symbolic-ref --quiet`), and the commit `HEAD` or
/// a branch names (`rev-parse --verify --quiet <name>^{commit}`). Each is
/// answered here, in the bytes and with the exit git gives, and [`output`]
/// hands that back in place of the process. **Anything else, or any doubt, is
/// `None`, and git is asked exactly as before**: this reads only the layout
/// it knows and declines every other.
///
/// **What it declines.** A repository using reftable or naming
/// `extensions.refStorage` at all, whatever value (a `reftable` directory in
/// the common git directory, or the word in its `config`). A name carrying
/// anything but a plain branch name, so every `^`, `~`, `:` or `@{` and every
/// hex string git might read as an object. A name some candidate of git's
/// resolution order names before or besides `refs/heads/<name>` -- a tag of
/// the same name, a ref under `refs/` or `refs/remotes/`, a file at the top of
/// the git directory -- since which one wins, and whether git warns, is git's
/// to say. A loose file that is a symbolic link, carries anything but one
/// object name or one `ref: refs/...` line, or names a symbolic ref through
/// another; a `packed-refs` line that is neither a ref nor a peeled object; a
/// ref name with a character outside the conservative set git always accepts.
///
/// **Loose first, then `packed-refs`, for a concurrent `pack-refs`.** git packs
/// by writing the new `packed-refs` (renamed into place, so a reader sees the
/// old file whole or the new one whole) and only then deleting the loose files
/// it packed. A loose file read before it is deleted is read; one already gone
/// was in the `packed-refs` read after. Read the other way round, a ref could
/// be packed after `packed-refs` was read and unlinked before its directory
/// was walked, and be missed: the case git's own reader retries. Deleting a
/// ref removes it from `packed-refs` first and its loose file second, so the
/// same order sees it present or absent, never resurrected from a stale copy
/// the loose file no longer shadows.
///
/// **Known differences**, accepted by the decision: a branch naming an object
/// that is not a commit is answered as a commit, where git would peel or
/// refuse it.
mod files {
    use std::collections::{BTreeMap, HashMap};
    use std::fs;
    use std::io::ErrorKind;
    use std::path::Path;
    use std::process::{ExitStatus, Output};

    const PLANE: [&str; 3] = [
        "for-each-ref",
        "--format=%(refname)%09%(objectname)",
        super::ANK_NAMESPACE,
    ];

    /// The answer to `args` run in `cwd`, read from the ref files, or `None`
    /// when git has to be asked.
    pub(super) fn answer(cwd: &Path, args: &[&str]) -> Option<Output> {
        let shape = Shape::of(args)?;
        let dirs = super::dirs(cwd).ok().flatten()?;
        if !readable(&dirs.common) {
            return None;
        }
        let at = At {
            git: &dirs.git,
            common: &dirs.common,
        };
        match shape {
            Shape::Plane => at.plane(),
            Shape::Symbolic(name) => at.symbolic(name),
            Shape::Commit(name) => at.commit(name),
        }
    }

    enum Shape<'a> {
        Plane,
        Symbolic(&'a str),
        Commit(&'a str),
    }

    impl<'a> Shape<'a> {
        fn of(args: &[&'a str]) -> Option<Shape<'a>> {
            if args == PLANE {
                return Some(Shape::Plane);
            }
            match args {
                ["symbolic-ref", "--quiet", name]
                    if *name == "HEAD" || *name == super::ORIGIN_HEAD =>
                {
                    Some(Shape::Symbolic(name))
                }
                ["rev-parse", "--verify", "--quiet", rev] => {
                    let name = rev.strip_suffix("^{commit}")?;
                    (name == "HEAD" || branch_name(name)).then_some(Shape::Commit(name))
                }
                _ => None,
            }
        }
    }

    /// Whether the repository keeps its refs in the files this reads.
    fn readable(common: &Path) -> bool {
        if fs::symlink_metadata(common.join("reftable")).is_ok() {
            return false;
        }
        // A key named so in any section, or an `[extensions]` header carrying
        // it on the same line, is enough to decline: a value is never read,
        // so a remote URL through a directory of that name is not one.
        match fs::read(common.join("config")) {
            Ok(bytes) => !String::from_utf8_lossy(&bytes).lines().any(|line| {
                let line = line.trim_start().to_ascii_lowercase();
                line.starts_with("refstorage")
                    || (line.starts_with('[') && line.contains("refstorage"))
            }),
            Err(_) => false,
        }
    }

    /// A component git accepts in every version and every platform: no
    /// character it forbids or treats specially, no leading dot, no `.lock`.
    fn component(c: &str) -> bool {
        !c.is_empty()
            && !c.starts_with('.')
            && !c.ends_with('.')
            && !c.ends_with(".lock")
            && !c.contains("..")
            && c.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+'))
    }

    fn ref_name(name: &str) -> bool {
        name.starts_with("refs/") && name.split('/').all(component)
    }

    /// A branch name as a user or a config writes it, and nothing git could
    /// read as anything else: no revision syntax, no object name.
    fn branch_name(name: &str) -> bool {
        !name.starts_with('-')
            && !name.bytes().all(|b| b.is_ascii_hexdigit())
            && name.split('/').all(component)
    }

    fn oid(s: &str) -> bool {
        matches!(s.len(), 40 | 64) && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// What a loose ref file holds.
    enum Loose {
        Absent,
        Object(String),
        Symbolic(String),
    }

    /// `None` is a file this does not read: git is asked.
    fn loose(path: &Path) -> Option<Loose> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(Loose::Absent),
            Err(_) => return None,
            Ok(m) if m.is_dir() => return Some(Loose::Absent),
            Ok(m) if !m.is_file() => return None,
            Ok(_) => {}
        }
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            // Gone between the stat and the read: deleted or packed, and the
            // packed file is read after.
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(Loose::Absent),
            Err(_) => return None,
        };
        let line = text.strip_suffix('\n').unwrap_or(&text);
        if let Some(target) = line.strip_prefix("ref: ") {
            return ref_name(target).then(|| Loose::Symbolic(target.to_string()));
        }
        oid(line).then(|| Loose::Object(line.to_string()))
    }

    /// `packed-refs`, name to object; empty when there is none, `None` when a
    /// line is one this does not read.
    fn packed(common: &Path) -> Option<HashMap<String, String>> {
        let text = match fs::read_to_string(common.join("packed-refs")) {
            Ok(t) => t,
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(HashMap::new()),
            Err(_) => return None,
        };
        let mut refs = HashMap::new();
        for line in text.lines() {
            if line.starts_with('#') {
                continue;
            }
            if let Some(peeled) = line.strip_prefix('^') {
                if !oid(peeled) {
                    return None;
                }
                continue;
            }
            let (object, name) = line.split_once(' ')?;
            if !oid(object) {
                return None;
            }
            refs.insert(name.to_string(), object.to_string());
        }
        Some(refs)
    }

    fn reply(code: i32, stdout: String) -> Option<Output> {
        #[cfg(unix)]
        let status = {
            use std::os::unix::process::ExitStatusExt;
            ExitStatus::from_raw(code << 8)
        };
        #[cfg(windows)]
        let status = {
            use std::os::windows::process::ExitStatusExt;
            ExitStatus::from_raw(code as u32)
        };
        Some(Output {
            status,
            stdout: stdout.into_bytes(),
            stderr: Vec::new(),
        })
    }

    struct At<'a> {
        /// This worktree's git directory, where `HEAD` is.
        git: &'a Path,
        /// The common one, where every other ref is.
        common: &'a Path,
    }

    impl At<'_> {
        fn file(&self, name: &str) -> std::path::PathBuf {
            let base = if name == "HEAD" {
                self.git
            } else {
                self.common
            };
            base.join(name)
        }

        /// `for-each-ref --format=%(refname)%09%(objectname) refs/ank/`.
        fn plane(&self) -> Option<Output> {
            let mut refs = BTreeMap::new();
            self.walk("refs/ank", &mut refs)?;
            for (name, object) in packed(self.common)? {
                if name.starts_with(super::ANK_NAMESPACE) {
                    if !ref_name(&name) {
                        return None;
                    }
                    refs.entry(name).or_insert(object);
                }
            }
            let listing = refs
                .iter()
                .map(|(name, object)| format!("{name}\t{object}\n"))
                .collect();
            reply(0, listing)
        }

        /// The loose refs under `prefix`, skipping what git's own walk skips:
        /// a name starting with a dot, and a `.lock` an update is writing.
        fn walk(&self, prefix: &str, into: &mut BTreeMap<String, String>) -> Option<()> {
            let entries = match fs::read_dir(self.common.join(prefix)) {
                Ok(e) => e,
                Err(e) if e.kind() == ErrorKind::NotFound => return Some(()),
                Err(_) => return None,
            };
            for entry in entries {
                let entry = entry.ok()?;
                let file = entry.file_name();
                let file = file.to_str()?;
                if file.starts_with('.') || file.ends_with(".lock") {
                    continue;
                }
                let name = format!("{prefix}/{file}");
                if !component(file) {
                    return None;
                }
                if entry.file_type().ok()?.is_dir() {
                    self.walk(&name, into)?;
                    continue;
                }
                match loose(&entry.path())? {
                    Loose::Object(object) => {
                        into.insert(name, object);
                    }
                    Loose::Absent => {}
                    Loose::Symbolic(_) => return None,
                }
            }
            Some(())
        }

        /// `symbolic-ref --quiet <name>`: the target and 0, or nothing and 1
        /// for a ref that is absent or not symbolic.
        fn symbolic(&self, name: &str) -> Option<Output> {
            match loose(&self.file(name))? {
                // A chain answers differently across git versions.
                Loose::Symbolic(target) => match loose(&self.file(&target))? {
                    Loose::Symbolic(_) => None,
                    _ => reply(0, format!("{target}\n")),
                },
                // No HEAD at all is not a repository git would read.
                Loose::Absent if name == "HEAD" => None,
                Loose::Object(_) | Loose::Absent => reply(1, String::new()),
            }
        }

        /// `rev-parse --verify --quiet <name>^{commit}`, for `HEAD` and a
        /// plain branch name.
        fn commit(&self, name: &str) -> Option<Output> {
            let packed = packed(self.common)?;
            let target = if name == "HEAD" {
                match loose(&self.file("HEAD"))? {
                    Loose::Object(object) => return reply(0, format!("{object}\n")),
                    Loose::Absent => return None,
                    Loose::Symbolic(target) => target,
                }
            } else {
                let branch = format!("{}{name}", super::HEADS_PREFIX);
                let others = [
                    self.git.join(name),
                    self.common.join(name),
                    self.common.join(format!("refs/{name}")),
                    self.common.join(format!("refs/tags/{name}")),
                    self.common.join(format!("refs/remotes/{name}")),
                    self.common.join(format!("refs/remotes/{name}/HEAD")),
                ];
                if others.iter().any(|p| fs::symlink_metadata(p).is_ok()) {
                    return None;
                }
                let claimed = [
                    format!("refs/{name}"),
                    format!("refs/tags/{name}"),
                    format!("refs/remotes/{name}"),
                    format!("refs/remotes/{name}/HEAD"),
                ];
                if claimed.iter().any(|n| packed.contains_key(n)) {
                    return None;
                }
                branch
            };
            // `HEAD` may name a per-worktree ref; only a branch is read here.
            if !target.starts_with(super::HEADS_PREFIX) {
                return None;
            }
            match loose(&self.common.join(&target))? {
                Loose::Object(object) => reply(0, format!("{object}\n")),
                Loose::Symbolic(_) => None,
                Loose::Absent => match packed.get(&target) {
                    Some(object) => reply(0, format!("{object}\n")),
                    // An unborn HEAD: git answers nothing, with 1. A branch
                    // that does not exist: git decides what else it names.
                    None if name == "HEAD" => reply(1, String::new()),
                    None => None,
                },
            }
        }
    }
}

/// Reads a symbolic ref in full form. `symbolic-ref --short` is avoided on
/// purpose: its shortening depends on the other refs present, where the full
/// name is a fixed prefix to strip. A ref that is absent or not symbolic is
/// not an error — it is the answer `None`.
fn symbolic_ref(cwd: &Path, name: &str) -> Result<Option<String>> {
    let out = output(cwd, &["symbolic-ref", "--quiet", name])?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(if text.is_empty() { None } else { Some(text) })
}

fn without_prefix(full: &str, prefix: &str) -> String {
    full.strip_prefix(prefix).unwrap_or(full).to_string()
}

/// The branch HEAD points at, which the completion ref records (§7). A
/// detached HEAD yields `None`: working detached is legitimate, and the record
/// simply carries no branch.
pub fn current_branch(cwd: &Path) -> Result<Option<String>> {
    Ok(symbolic_ref(cwd, "HEAD")?.map(|r| without_prefix(&r, HEADS_PREFIX)))
}

/// The branch `refs/remotes/origin/HEAD` designates, the fallback source for
/// the default branch. Absent — which is the case at level 0, and after some
/// clones — yields `None`, and it is [`resolve_default_branch`] that decides
/// what to make of it.
pub fn origin_head(cwd: &Path) -> Result<Option<String>> {
    Ok(symbolic_ref(cwd, ORIGIN_HEAD)?.map(|r| without_prefix(&r, ORIGIN_PREFIX)))
}

/// Whether `ancestor` is reachable from `descendant`.
///
/// Serves the diagnostic and never the pruning decision: a completion ref is
/// pruned on what the task file says on the default branch, because `done`
/// writes to the working tree and the commit it records is frequently already
/// an ancestor (ADR-6d8736c04cfa).
pub fn is_ancestor(cwd: &Path, ancestor: &str, descendant: &str) -> Result<bool> {
    let args = ["merge-base", "--is-ancestor", ancestor, descendant];
    let out = output(cwd, &args)?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        // 128 for an unknown revision, no code at all if a signal killed it.
        // The realistic cause is a commit produced in another clone.
        _ => Err(failed(&args, &out).with_hint("git fetch origin")),
    }
}

/// The commit `a` and `b` last shared, or `None` where they share none or
/// either fails to resolve.
///
/// What a checkout is about to bring to the default branch is what it changed
/// since this commit, and nothing the default branch did afterwards: a format
/// migration that landed there after the branch was cut is not this branch's
/// edit (ADR-4004eb9be5e9). One process, whatever the corpus holds.
pub fn merge_base(cwd: &Path, a: &str, b: &str) -> Result<Option<String>> {
    let out = output(cwd, &["merge-base", a, b])?;
    if !out.status.success() {
        return Ok(None);
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!sha.is_empty()).then_some(sha))
}

/// The files the commits since `HEAD` left the newest of `revs` changed,
/// deletions included: what `diff-tree` names between the base and `HEAD`, so
/// that what the default branch did afterwards, merged in or not, is never
/// this branch's change. `None` where no base can be established.
///
/// The base is the best common ancestor of `HEAD` and every one of `revs` at
/// once, a single `merge-base`. Where one of them is an ancestor of the other,
/// as a local default branch lagging its remote-tracking twin in a linked
/// worktree is, that is the newer one's own merge-base with `HEAD`; the older
/// one could only push the base back and charge this branch with every commit
/// the default branch gained since (TASK-30538cb58857). Two processes.
///
/// Where one of `revs` does not resolve, `merge-base` refuses them all, and
/// each is tried alone with `diff-tree --merge-base`, one process apiece, so a
/// clone that never checked the default branch out still has a base to
/// measure from, its remote-tracking branch.
pub fn committed_since(cwd: &Path, revs: &[String]) -> Option<Vec<String>> {
    let mut args = vec!["merge-base", "HEAD"];
    args.extend(revs.iter().map(String::as_str));
    let out = output(cwd, &args).ok()?;
    let base = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !base.is_empty() {
        let args = ["diff-tree", "-r", "-z", "--name-only", &base, "HEAD"];
        let out = output(cwd, &args).ok()?;
        return out.status.success().then(|| paths_of(&out.stdout));
    }
    for rev in revs {
        let args = [
            "diff-tree",
            "--merge-base",
            "-r",
            "-z",
            "--name-only",
            rev.as_str(),
            "HEAD",
        ];
        let Ok(out) = output(cwd, &args) else {
            return None;
        };
        if out.status.success() {
            return Some(paths_of(&out.stdout));
        }
    }
    None
}

/// The blob HEAD records for each of `paths`, in order, `None` for a path it
/// does not carry. One `cat-file --batch-check`, whatever `paths` holds.
pub fn head_blobs(cwd: &Path, paths: &[&str]) -> Result<Vec<Option<String>>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = String::new();
    for p in paths {
        input.push_str("HEAD:");
        input.push_str(p);
        input.push('\n');
    }
    let args = ["cat-file", "--batch-check"];
    let out = output_with_stdin(cwd, &args, input.as_bytes())?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let answers = String::from_utf8_lossy(&out.stdout);
    let recorded: Vec<Option<String>> = answers
        .lines()
        .map(|l| {
            let mut parts = l.split(' ');
            match (parts.next(), parts.next()) {
                (Some(oid), Some("blob")) => Some(oid.to_string()),
                _ => None,
            }
        })
        .collect();
    if recorded.len() != paths.len() {
        return Err(failed(&args, &out));
    }
    Ok(recorded)
}

/// A file as it appears on `rev`, not as the working tree holds it. That
/// distinction is the whole point: the pruning predicate asks what the default
/// branch carries, and `done` writes only to the tree (§7, §12).
///
/// `path` is repository-relative and uses `/`, which is git's own syntax on
/// the three platforms. A path absent from that revision yields `None`; an
/// unresolvable `rev` is an environment error, so that a mistyped
/// `default_branch` cannot read as "no task ever finished".
pub fn file_at(cwd: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    // The revision is checked first because git answers both cases with the
    // same exit code, and telling them apart from stderr would be exactly the
    // fragility the plumbing rule exists to avoid.
    // **Asked once per revision and not once per file** (TASK-1b3d7b61dc8f).
    // A branch does not move under a running process, and `check` reads one
    // file per entity from the same one: 99 of the 447 git starts on this
    // repository were this question, re-asked, at 61 ms each. The answer is
    // cached, the error is not -- an unresolvable revision is raised every time
    // it is asked about, so a caller that ignores the first refusal is refused
    // again rather than silently served.
    // Read from the batch when one was loaded for this revision, and asked of
    // git when it was not (TASK-5f05e0c22f7b). An accelerator and never the
    // authority: a path the batch does not carry is a path git is asked about,
    // which is also what keeps a caller outside `check` answering correctly.
    if let Some(hit) = preloaded(cwd, rev, path) {
        return Ok(hit);
    }
    if !resolves(cwd, rev)? {
        return Err(CliError::new(
            ExitCode::Environment,
            format!("branch {rev} not found in this repository"),
        )
        .with_hint(format!("git fetch origin {rev}")));
    }
    let target = format!("{rev}:{path}");
    let out = output(cwd, &["cat-file", "-p", target.as_str()])?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).to_string()))
}

/// The same call as [`output`], with bytes handed to git on stdin.
///
/// One command reading what another produced is the shape `diff-tree --stdin`
/// wants, and doing it in-process rather than through a pipeline keeps §13's
/// rule that no shell stands between ank and git.
pub fn output_with_stdin(cwd: &Path, args: &[&str], input: &[u8]) -> Result<Output> {
    use std::io::Write as _;
    debug_assert!(
        verb_of(args)
            .map(|a| PLUMBING.contains(&a))
            .unwrap_or(false),
        "porcelain forbidden (ADR-9307e5d214a7): {args:?}"
    );
    if verb_of(args).is_some_and(moves_refs) {
        forget();
    }
    let fail = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::NotFound {
            env_missing()
        } else {
            CliError::new(
                ExitCode::Environment,
                format!("git {}: {e}", args.join(" ")),
            )
        }
    };
    let mut child = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(fail)?;
    // Written from a thread of its own while this one collects the output
    // (TASK-f2b8aedcd9a4): written whole first, git blocks on a full stdout
    // pipe while this side blocks on a full stdin pipe, which hung `done` at
    // 3194 paths of 40 bytes, two 64 KiB pipes' worth. The result is
    // deliberately ignored: git closing stdin early is how it says it has read
    // enough, and a broken pipe there is an answer rather than a failure.
    let sink = child.stdin.take();
    std::thread::scope(|s| {
        if let Some(mut sink) = sink {
            s.spawn(move || {
                let _ = sink.write_all(input);
            });
        }
        child.wait_with_output().map_err(fail)
    })
}

/// Reads many objects in one process.
///
/// **One `cat-file --batch` where there was one `cat-file -p` per object**
/// (TASK-5f05e0c22f7b). The coordination plane holds one ref per claim and per
/// proof, and reading them one at a time cost a process each -- 95 of them on
/// this repository, at 61 ms a start, paid by `check`, `find`, `graph`, `scope`
/// and `status` alike.
///
/// **The framing is a size, never a separator**, which is the whole reason this
/// mode exists: git answers `<name> <type> <size>` on one line, then exactly
/// that many bytes, then a newline. A record therefore cannot be confused with
/// content that happens to look like a header, and content containing a newline
/// -- which every record here does -- is read exactly as long as it is. The
/// lesson was paid for in TASK-1b3d7b61dc8f, where a separator a record could
/// contain silently swallowed every ratification after the first commit with no
/// body.
///
/// A name git cannot resolve comes back as `<name> missing` and is simply
/// absent from the answer, which is what every caller already means by a lookup
/// that found nothing.
///
/// Bytes and not text: the size is a byte count, so slicing a lossily decoded
/// string would cut in the wrong place the first time an object carried
/// something that is not UTF-8. The values are decoded one at a time, after the
/// framing has done its work.
pub fn cat_file_batch(cwd: &Path, objects: &[String]) -> Result<HashMap<String, String>> {
    let mut found = HashMap::new();
    if objects.is_empty() {
        return Ok(found);
    }
    let mut input = String::new();
    for o in objects {
        input.push_str(o);
        input.push('\n');
    }
    let out = output_with_stdin(cwd, &["cat-file", "--batch"], input.as_bytes())?;
    if !out.status.success() {
        return Ok(found);
    }
    let body = out.stdout;
    let mut at = 0usize;
    while at < body.len() {
        let Some(eol) = body[at..].iter().position(|b| *b == b'\n') else {
            break;
        };
        let header = String::from_utf8_lossy(&body[at..at + eol]).to_string();
        at += eol + 1;
        let mut parts = header.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let (Some(_kind), Some(size)) = (parts.next(), parts.next()) else {
            // `<name> missing`, and the caller learns it by absence.
            continue;
        };
        let Ok(size) = size.parse::<usize>() else {
            break;
        };
        if at + size > body.len() {
            break;
        }
        let value = String::from_utf8_lossy(&body[at..at + size]).to_string();
        // The size, then git's own trailing newline.
        at += size + 1;
        found.insert(name.to_string(), value);
    }
    Ok(found)
}

/// Every entity file the default branch carries, read in one process and kept
/// for the process.
///
/// **A path lookup cannot be keyed on what git echoes back.** For an object
/// named by sha, `--batch` repeats the name it was given; for `<rev>:<path>` it
/// answers with the blob's own object name, which is not what was asked. So the
/// alignment here is positional, and it is safe for the one reason that makes
/// positional alignment ever safe: git emits **exactly one response per input
/// line, in order**, and a path it cannot resolve still emits one, echoing the
/// input followed by `missing`. The count is asserted rather than assumed.
///
/// Keyed on the revision as well as the repository, because the whole point of
/// reading here is that the default branch and the working tree disagree (§7).
/// `entries` pairs a path with what the caller already knows its content to be
/// at `rev`. A `Some` is taken as the answer and git is never asked for it; the
/// `None`s are what the batch goes and reads.
///
/// **The caller knows because the object names agree** (TASK-2ba2619b90e2).
/// git records the blob of every file in a tree, and `hash-object` gives the
/// same for the working copy: where the two match, the bytes match, and reading
/// them out of the object store to learn what is already on disk is moving the
/// corpus to answer a question about hashes. On a checkout level with the
/// default branch, every entry is seeded and the batch reads nothing at all.
pub fn preload_at(cwd: &Path, rev: &str, entries: &[(String, Option<String>)]) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    // **Reloaded on every call, never reused across one.** A branch moves: a
    // test commits between two inspections, `done` writes and reads back. The
    // map is only ever right for the tip it was read at, so keeping it would
    // serve a task as finished on the default branch when it is not -- the one
    // direction this must never be wrong in. Refreshing costs one process per
    // inspection, which is the price this whole task exists to pay once instead
    // of per entity.
    let key = (cwd.to_path_buf(), rev.to_string());
    let memo = PRELOADED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut found: HashMap<String, Option<String>> = HashMap::new();
    let asked: Vec<&String> = entries
        .iter()
        .filter(|(_, known)| known.is_none())
        .map(|(path, _)| path)
        .collect();
    let names: Vec<String> = asked.iter().map(|p| format!("{rev}:{p}")).collect();
    let answers = cat_file_batch_ordered(cwd, &names)?;
    // A short answer means the framing was misread, and a half-filled map would
    // report entities as absent from the branch that carries them -- which is a
    // task called unfinished, not a slow tool. Nothing is stored in that case
    // and every caller falls back to asking git itself.
    if answers.len() != asked.len() {
        if let Ok(mut seen) = memo.lock() {
            seen.insert(key, found);
        }
        return Ok(());
    }
    for (path, answer) in asked.into_iter().zip(answers) {
        found.insert(path.clone(), answer);
    }
    // The seeded ones last, and they cannot collide with the read ones: a path
    // is in exactly one of the two lists.
    for (path, known) in entries {
        if let Some(text) = known {
            found.insert(path.clone(), Some(text.clone()));
        }
    }
    if let Ok(mut seen) = memo.lock() {
        seen.insert(key, found);
    }
    Ok(())
}

type Preloaded = OnceLock<Mutex<HashMap<(PathBuf, String), HashMap<String, Option<String>>>>>;
static PRELOADED: Preloaded = OnceLock::new();

/// What [`preload_at`] holds for this path, or `None` when it was never asked
/// to hold it.
fn preloaded(cwd: &Path, rev: &str, path: &str) -> Option<Option<String>> {
    let memo = PRELOADED.get()?;
    let seen = memo.lock().ok()?;
    seen.get(&(cwd.to_path_buf(), rev.to_string()))?
        .get(path)
        .cloned()
}

/// One file a tree holds: its mode, its object name and its name in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    pub mode: String,
    pub object: String,
    pub name: String,
}

impl TreeEntry {
    /// What `cat-file -p` prints as `blob`: a file or a symlink, and neither a
    /// subtree (`40000`) nor a submodule (`160000`).
    pub fn is_blob(&self) -> bool {
        self.mode != "40000" && self.mode != "160000"
    }
}

/// The directories `paths` name at `rev`, listed in **one** process.
///
/// **One `cat-file --batch` where there was one `cat-file -p` per directory**
/// (TASK-5395fef418b7). The corpus of a revision lives in the directory the
/// layout names and in the two it used to, and listing them one at a time paid
/// three processes per revision whether those directories existed or not.
///
/// Aligned with `paths` on the rule [`preload_at`] states. A path the revision
/// does not carry, or carries as something other than a directory, answers
/// `None`. An unresolvable `rev` is the environment error [`file_at`] raises.
///
/// `--batch` prints a tree in git's raw object format and not as `-p` does:
/// `<mode> SP <name> NUL <hash>` per entry, the hash in binary. Its length is
/// the one the header's own object name states in hex, which keeps a SHA-256
/// repository read as correctly as a SHA-1 one.
pub fn trees_at(cwd: &Path, rev: &str, paths: &[String]) -> Result<Vec<Option<Vec<TreeEntry>>>> {
    Ok(trees_at_and(cwd, rev, paths, &[])?.0)
}

/// [`trees_at`], and in the same process the trees `also` names, each spelt
/// `<rev>:<path>` in full (TASK-1a180fbf2009).
///
/// Only `rev` is resolved first. A name in `also` whose revision does not
/// resolve -- `HEAD` on an unborn branch -- is a path git reports missing, so
/// it answers `None` like any absent path and costs no `rev-parse` of its own:
/// a caller that needs to tell the two apart asks [`trees_at`] instead.
pub fn trees_at_and(
    cwd: &Path,
    rev: &str,
    paths: &[String],
    also: &[String],
) -> Result<(Vec<Option<Vec<TreeEntry>>>, Vec<Option<Vec<TreeEntry>>>)> {
    if paths.is_empty() && also.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    if !paths.is_empty() && !resolves(cwd, rev)? {
        return Err(CliError::new(
            ExitCode::Environment,
            format!("branch {rev} not found in this repository"),
        )
        .with_hint(format!("git fetch origin {rev}")));
    }
    let names: Vec<String> = paths
        .iter()
        .map(|p| format!("{rev}:{p}"))
        .chain(also.iter().cloned())
        .collect();
    let mut answers: Vec<Option<Vec<TreeEntry>>> = cat_file_batch_raw(cwd, &names)?
        .into_iter()
        .map(|answer| match answer {
            Some((object, kind, body)) if kind == "tree" => {
                Some(tree_entries(&body, object.len() / 2))
            }
            _ => None,
        })
        .collect();
    // A batch that failed outright answers nothing at all; aligned, the two
    // halves are then both empty of answers rather than shifted.
    answers.resize(names.len(), None);
    let rest = answers.split_off(paths.len());
    Ok((answers, rest))
}

/// The entries of a raw tree object whose hashes are `hash_len` bytes long.
fn tree_entries(body: &[u8], hash_len: usize) -> Vec<TreeEntry> {
    let mut entries = Vec::new();
    let mut at = 0usize;
    while at < body.len() {
        let Some(nul) = body[at..].iter().position(|b| *b == 0) else {
            break;
        };
        let head = String::from_utf8_lossy(&body[at..at + nul]).to_string();
        at += nul + 1;
        if hash_len == 0 || at + hash_len > body.len() {
            break;
        }
        let object: String = body[at..at + hash_len]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        at += hash_len;
        let Some((mode, name)) = head.split_once(' ') else {
            continue;
        };
        entries.push(TreeEntry {
            mode: mode.to_string(),
            object,
            name: name.to_string(),
        });
    }
    entries
}

/// The same batch as [`cat_file_batch`], answered in the order it was asked.
///
/// Split out rather than folded in, because the two callers key differently and
/// the difference is not cosmetic: a caller naming objects by sha reads the
/// answer back by name, and a caller naming `<rev>:<path>` cannot.
pub fn cat_file_batch_ordered(cwd: &Path, names: &[String]) -> Result<Vec<Option<String>>> {
    Ok(cat_file_batch_raw(cwd, names)?
        .into_iter()
        .map(|answer| answer.map(|(_, _, body)| String::from_utf8_lossy(&body).to_string()))
        .collect())
}

/// The ordered batch, each answer left as git framed it: the object name and
/// type from the header, and the bytes undecoded, because a tree is not text.
fn cat_file_batch_raw(
    cwd: &Path,
    names: &[String],
) -> Result<Vec<Option<(String, String, Vec<u8>)>>> {
    let mut out = Vec::with_capacity(names.len());
    if names.is_empty() {
        return Ok(out);
    }
    let mut input = String::new();
    for name in names {
        input.push_str(name);
        input.push('\n');
    }
    let answered = output_with_stdin(cwd, &["cat-file", "--batch"], input.as_bytes())?;
    if !answered.status.success() {
        return Ok(out);
    }
    let body = answered.stdout;
    let mut at = 0usize;
    while at < body.len() {
        let Some(eol) = body[at..].iter().position(|b| *b == b'\n') else {
            break;
        };
        let header = String::from_utf8_lossy(&body[at..at + eol]).to_string();
        at += eol + 1;
        let mut parts = header.split_whitespace();
        let name = parts.next().unwrap_or_default().to_string();
        let (Some(kind), Some(size)) = (parts.next(), parts.next()) else {
            // `<input> missing`, which is a response and keeps the alignment.
            out.push(None);
            continue;
        };
        let Ok(size) = size.parse::<usize>() else {
            break;
        };
        if at + size > body.len() {
            break;
        }
        out.push(Some((name, kind.to_string(), body[at..at + size].to_vec())));
        at += size + 1;
    }
    Ok(out)
}

/// The commit a peer's default branch points at, and the ref that answered:
/// `refs/heads/<branch>` first, `refs/remotes/origin/<branch>` second, the
/// base [`crate::verify`] already measures against (ADR-09b985a5627e).
///
/// **One `for-each-ref` for both candidates**, never a `rev-parse` each. A
/// pattern also matches the refs below it (`refs/heads/main/x`), so the answer
/// is filtered on the exact name. `None` when neither exists, which the caller
/// turns into one warning and the local answer.
pub fn default_tip(cwd: &Path, branch: &str) -> Result<Option<(String, String)>> {
    let local = format!("{HEADS_PREFIX}{branch}");
    let remote = format!("{ORIGIN_PREFIX}{branch}");
    let args = [
        "for-each-ref",
        "--format=%(objectname) %(refname)",
        local.as_str(),
        remote.as_str(),
    ];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let found: HashMap<&str, &str> = text
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(object, name)| (name, object))
        .collect();
    Ok([local, remote]
        .into_iter()
        .find_map(|r| found.get(r.as_str()).map(|o| (o.to_string(), r.clone()))))
}

/// Every file below `path` in the tree of `rev`, as paths relative to `path`
/// (`/`-separated) with their bytes, or `None` when `rev` does not carry
/// `path` as a directory.
///
/// **One `cat-file --batch` for the whole walk**, driven a request at a time:
/// the next object to ask for is only known once the tree naming it has been
/// read, so the batch is fed interactively rather than all at once. A level
/// per process would grow with the depth of the layout, and a process per
/// file is the regression ADR-cc65bd2fbb36 forbids. `path` may be spelt
/// `./<dir>`, which git resolves against `cwd`: a corpus nested below its
/// repository's root is then read without asking where that root is.
///
/// Symlinks are skipped: a link in a tree is a path, not content, and nothing
/// in a corpus is one.
pub fn files_at(cwd: &Path, rev: &str, path: &str) -> Result<Option<Vec<(String, Vec<u8>)>>> {
    use std::io::{BufRead as _, Read as _, Write as _};
    let args = ["cat-file", "--batch"];
    let fail = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::NotFound {
            env_missing()
        } else {
            CliError::new(ExitCode::Environment, format!("git cat-file --batch: {e}"))
        }
    };
    let mut child = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(fail)?;
    let mut sink = child.stdin.take().expect("stdin is piped");
    let mut source = std::io::BufReader::new(child.stdout.take().expect("stdout is piped"));
    // One request, one response: `<name> <type> <size>\n<bytes>\n`, or
    // `<input> missing\n`.
    let mut ask = |name: &str| -> std::io::Result<Option<(String, String, Vec<u8>)>> {
        sink.write_all(name.as_bytes())?;
        sink.write_all(b"\n")?;
        sink.flush()?;
        let mut header = String::new();
        if source.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        let mut parts = header.split_whitespace();
        let object = parts.next().unwrap_or_default().to_string();
        let (Some(kind), Some(size)) = (parts.next(), parts.next()) else {
            return Ok(None);
        };
        let Ok(size) = size.parse::<usize>() else {
            return Ok(None);
        };
        let mut body = vec![0u8; size + 1];
        source.read_exact(&mut body)?;
        body.truncate(size);
        Ok(Some((object, kind.to_string(), body)))
    };
    let walked = (|| -> std::io::Result<Option<Vec<(String, Vec<u8>)>>> {
        let Some((object, kind, body)) = ask(&format!("{rev}:{path}"))? else {
            return Ok(None);
        };
        if kind != "tree" {
            return Ok(None);
        }
        let hash_len = object.len() / 2;
        let mut files = Vec::new();
        let mut trees = vec![(String::new(), body)];
        while let Some((prefix, body)) = trees.pop() {
            for entry in tree_entries(&body, hash_len) {
                let name = match prefix.is_empty() {
                    true => entry.name.clone(),
                    false => format!("{prefix}/{}", entry.name),
                };
                if entry.mode == "120000" || entry.mode == "160000" {
                    continue;
                }
                let Some((_, kind, content)) = ask(&entry.object)? else {
                    continue;
                };
                match kind.as_str() {
                    "tree" => trees.push((name, content)),
                    "blob" => files.push((name, content)),
                    _ => {}
                }
            }
        }
        Ok(Some(files))
    })();
    drop(ask);
    drop(sink);
    let _ = child.wait();
    walked.map_err(fail)
}

/// Whether `rev` names a commit in this repository, asked once per revision.
///
/// Split out and memoised rather than inlined: the question is about the
/// repository and the answer cannot change while one process runs, so asking it
/// again is a process start bought for nothing.
fn resolves(cwd: &Path, rev: &str) -> Result<bool> {
    static SEEN: OnceLock<Mutex<HashMap<(PathBuf, String), bool>>> = OnceLock::new();
    let memo = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (cwd.to_path_buf(), rev.to_string());
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(&key) {
            return Ok(*hit);
        }
    }
    let commit = format!("{rev}^{{commit}}");
    let verified = output(cwd, &["rev-parse", "--verify", "--quiet", commit.as_str()])?
        .status
        .success();
    if let Ok(mut seen) = memo.lock() {
        seen.insert(key, verified);
    }
    Ok(verified)
}

/// Where a path went, when the commit that removed it recorded a rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    /// The path the file carries now, repository-relative, `/`-separated.
    pub to: String,
    /// The commit that moved it, abbreviated for a reader to paste back.
    pub sha: String,
}

/// Every commit `HEAD` reaches, newest first, with the records
/// `--name-status` gives for each.
///
/// **One walk answers what used to be two plumbing calls per dead scope**
/// (TASK-1b3d7b61dc8f). `rev-list -1 HEAD -- <path>` followed by `diff-tree`
/// answers one path, and a corpus with a hundred dead scopes paid two hundred
/// process starts for it: 25 of the 44 seconds `check` took on this repository,
/// measured on 2026-08-20, because a process start costs 100 to 200 ms here and
/// each `rev-list` walks history until it finds its path, or all of it when git
/// never knew that path. The same records come out of one `git log` in 339 ms,
/// and the count no longer grows with the corpus.
///
/// The records are kept as the **bytes git emitted** rather than as a parsed
/// structure, so every question below is answered by the same pure readers that
/// read `diff-tree` before: [`records`], [`rename_target`], [`moved_prefix`] and
/// [`deletes`] are untouched, and the alignment rule they encode is not
/// reimplemented here.
#[derive(Debug, Default)]
pub struct History {
    /// The sha and the `--name-status -z` records of each commit, newest first.
    commits: Vec<(String, String)>,
}

/// The pathspecs that narrow the walk to the commits a dead-scope explanation
/// can be answered from, or `None` to walk everything.
///
/// **Measured on this repository** (957 commits, 21 distinct dead globs, 17
/// pathspecs after the reduction below, release build, warm, idle machine): the
/// walk selects 140 commits instead of 957 and costs 249 ms against 346 ms,
/// medians of seven alternating runs. A quarter, and not the four fifths the
/// commit count suggests, because the selection is not free: `rev-list` now
/// diffs every commit against the pathspec where it used to print names, and it
/// takes back most of what `diff-tree` stops paying (TASK-0515cfe21421).
///
/// **Ancestors subsume descendants.** A pathspec matches the path and
/// everything beneath it, which is the rule [`History::last_change`] applies
/// too, so asking for `docs/spec.md` beside `docs` selects not one commit more
/// and lengthens the command line.
///
/// **`:(literal)` rather than git's default globbing**, because the question
/// the caller will ask is literal: `last_change` compares with `==` and a
/// prefix test, so a scope that never reduced to a directory names a path git
/// simply never had, and it must select nothing here exactly as it matches
/// nothing there.
///
/// **A bound on the command line, and the whole walk beyond it.** A corpus
/// carrying hundreds of dead scopes in unrelated directories would build an
/// argument list Windows refuses at 32767 characters, and a walk that fails to
/// start explains nothing at all where the wide one merely costs more. The
/// bound is on the bytes rather than on the count, since it is bytes the
/// operating system refuses.
fn narrowing(asked: &[String]) -> Option<Vec<String>> {
    const MAGIC: &str = ":(literal)";
    /// Well under the 32767 characters Windows allows, since the pathspecs are
    /// not the whole command line and the margin costs nothing: past it the
    /// walk is wide, which is what it always was.
    const BUDGET: usize = 8192;
    if asked.is_empty() {
        return None;
    }
    let mut sorted: Vec<&str> = asked.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut kept: Vec<&str> = Vec::new();
    for path in sorted {
        // Sorted, so an ancestor is always already kept when its descendant
        // arrives, and one comparison against the last kept prefix would still
        // miss `a`, `a-b`, `a/c` -- where `a-b` sorts between the two.
        if kept
            .iter()
            .any(|k| path == *k || path.starts_with(&format!("{k}/")))
        {
            continue;
        }
        kept.push(path);
    }
    let bytes: usize = kept.iter().map(|p| p.len() + MAGIC.len() + 1).sum();
    if bytes > BUDGET {
        return None;
    }
    Some(kept.into_iter().map(|p| format!("{MAGIC}{p}")).collect())
}

/// Reads the whole history in one call.
///
/// `--format=%x00%H` frames it: `-z` terminates the format with a NUL of its
/// own, so a commit arrives as an **empty field followed by its sha**, and an
/// empty field is a frame no path can forge. A path is never empty, where a path
/// of forty hexadecimal characters is perfectly possible.
///
/// **No `--full-history`**, which is what keeps this the same question the
/// per-path calls asked: default simplification walks to the commit that made a
/// change rather than to the merges that carried it, and a merge is a commit
/// `--name-status` prints nothing for.
///
/// **A pathspec, and only where the caller supplied one** (TASK-0515cfe21421).
/// `asked` is every path a dead-scope explanation will be asked about, known
/// before the walk because the verdicts already are; empty, or too long to hand
/// an operating system, and the walk is the whole history exactly as it was. It
/// narrows which commits are listed and never what `diff-tree` is shown of
/// them: rename detection needs the other side of a rename, and the other side
/// is by definition a path no dead scope names, so limiting the diff would turn
/// a rename this exists to report into a bare deletion.
///
/// The commit [`History::last_change`] finds is the same under both, and the
/// reason is the sentence above: default simplification follows a parent the
/// change is actually on, and a merge it does show carries no records for
/// `diff-tree` to print, so both walks step over it to the same commit
/// underneath. Measured rather than only argued: on this repository the four
/// readers below answer identically for all twenty-one asked paths, wide walk
/// against narrow, over seven runs.
pub fn history(cwd: &Path, asked: &[String]) -> Result<History> {
    let mut argv: Vec<String> = vec!["rev-list".to_string(), "HEAD".to_string()];
    if let Some(specs) = narrowing(asked) {
        argv.push("--".to_string());
        argv.extend(specs);
    }
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let listed = output(cwd, &args)?;
    if !listed.status.success() {
        return Ok(History::default());
    }
    let shas = String::from_utf8_lossy(&listed.stdout).to_string();
    if shas.trim().is_empty() {
        return Ok(History::default());
    }
    let args = ["diff-tree", "--stdin", "-r", "-M", "-z", "--name-status"];
    let out = output_with_stdin(cwd, &args, shas.as_bytes())?;
    // A repository with no HEAD has no history to read, and that is not an error
    // here: the caller reports the dead scope either way and only loses the
    // explanation, which is what `None` means throughout this file.
    if !out.status.success() {
        return Ok(History::default());
    }
    Ok(History::parse(&String::from_utf8_lossy(&out.stdout)))
}

impl History {
    /// Splits the walk into commits, keeping each one's records as git wrote
    /// them.
    ///
    /// The newline is the one wrinkle: git puts one between the format and the
    /// first record, so the first status arrives as `\nA` and would fail the
    /// `R`/`C` test that decides whether a record carries one path or two,
    /// misaligning every record after it. That is exactly how an answer becomes
    /// wrong for a path nobody asked about.
    fn parse(text: &str) -> History {
        let is_sha = |f: &str| f.len() == 40 && f.bytes().all(|b| b.is_ascii_hexdigit());
        let mut commits: Vec<(String, String)> = Vec::new();
        let mut current: Option<(String, Vec<String>)> = None;
        let mut fields = text.split('\0').filter(|f| !f.is_empty());
        while let Some(field) = fields.next() {
            if is_sha(field) {
                if let Some((sha, records)) = current.take() {
                    commits.push((sha, joined(&records)));
                }
                current = Some((field.to_string(), Vec::new()));
                continue;
            }
            // One record, taken whole: a status carries one path, or two when it
            // is `R` or `C`. Consuming it here rather than field by field is what
            // keeps a path out of the commit test above -- a path is never at a
            // record boundary, which is the whole reason that test is safe.
            let pair = field.starts_with('R') || field.starts_with('C');
            let mut record = vec![field.to_string()];
            for _ in 0..(1 + usize::from(pair)) {
                match fields.next() {
                    Some(path) => record.push(path.to_string()),
                    None => break,
                }
            }
            if let Some((_, records)) = current.as_mut() {
                records.extend(record);
            }
        }
        if let Some((sha, records)) = current.take() {
            commits.push((sha, joined(&records)));
        }
        History { commits }
    }

    /// The newest commit whose records touch `path`, and those records.
    ///
    /// The pathspec rule git applies, stated once: `-- <path>` matches the path
    /// itself and everything beneath it, which is what lets one function serve
    /// both a file and the literal prefix of a glob. Both sides of a rename
    /// count, because a commit that moved a file *to* this path changed it just
    /// as much as one that moved it away.
    fn last_change(&self, path: &str) -> Option<(&str, &str)> {
        let under = format!("{path}/");
        let touches = |p: &str| p == path || p.starts_with(under.as_str());
        self.commits
            .iter()
            .find(|(_, diff)| {
                records(diff).any(|(_, src, dst)| touches(src) || dst.is_some_and(touches))
            })
            .map(|(sha, diff)| (sha.as_str(), diff.as_str()))
    }

    /// The rename that killed `path`, or `None` when git cannot name one
    /// (ADR-3094538d831e).
    ///
    /// `None` is the honest answer for everything this cannot explain: a
    /// deletion, a move under git's similarity threshold, a path renamed by a
    /// merge, a shallow clone, a repository with no `HEAD`. The caller must
    /// never render any of them as a claim about what happened to the file.
    pub fn rename_of(&self, path: &str) -> Option<Rename> {
        let (sha, diff) = self.last_change(path)?;
        rename_target(diff, path).map(|to| Rename {
            to,
            sha: sha.chars().take(12).collect(),
        })
    }

    /// Where a *directory* went, when the commit that emptied it recorded its
    /// files as renamed into one other directory.
    ///
    /// What serves a glob, which [`History::rename_of`] cannot: git answers
    /// about a path and has none for `src/**`, so the caller asks about the
    /// literal prefix and this reads the answer back as a directory.
    pub fn directory_rename_of(&self, prefix: &str) -> Option<Rename> {
        let (sha, diff) = self.last_change(prefix)?;
        moved_prefix(diff, prefix).map(|to| Rename {
            to,
            sha: sha.chars().take(12).collect(),
        })
    }

    /// The commit that removed `path`, when the last change git records to it is
    /// a deletion.
    ///
    /// Asked after [`History::rename_of`] and never instead of it: a commit that
    /// removes a file and adds a similar one is recorded as a rename, and the
    /// rename is the better answer because it names a place the reader can
    /// follow.
    pub fn deletion_of(&self, path: &str) -> Option<String> {
        let (sha, diff) = self.last_change(path)?;
        deletes(diff, path).then(|| sha.chars().take(12).collect())
    }

    /// The last commit to touch `prefix`, and the paths under it that commit
    /// deleted.
    ///
    /// The paths are returned rather than reduced to a yes, and that is the
    /// whole difference from [`History::deletion_of`]. A prefix is not the
    /// scope: `src/**/*.rs` asks about `src`, and a commit that deleted
    /// `src/notes.md` there says nothing about the scope that died. Only the
    /// caller holds the glob, so only the caller can say whether a deleted path
    /// is one this scope covered.
    pub fn deletions_under(&self, prefix: &str) -> Option<(String, Vec<String>)> {
        let (sha, diff) = self.last_change(prefix)?;
        let under = format!("{prefix}/");
        let deleted: Vec<String> = records(diff)
            .filter(|(status, src, _)| status.starts_with('D') && src.starts_with(under.as_str()))
            .map(|(_, src, _)| src.to_string())
            .collect();
        Some((sha.chars().take(12).collect(), deleted))
    }
}

/// The records of one commit, back in the shape `diff-tree` handed the readers
/// below: NUL-terminated fields, so nothing downstream has to know which of the
/// two commands produced them.
fn joined(records: &[String]) -> String {
    let mut out = String::new();
    for r in records {
        out.push_str(r);
        out.push('\0');
    }
    out
}

/// The rename that killed `path`, or `None` when git cannot name one
/// (ADR-3094538d831e).
///
/// Two plumbing calls and no porcelain. `rev-list -1 HEAD -- <path>` is the
/// last commit that touched the path, and `diff-tree` on that commit is what
/// says whether the touch was a rename.
///
/// **No `--full-history` here, and the difference from [`ratification_at`] is
/// deliberate.** There the target is one specific commit, identified by its
/// subject, and simplification dropping it would lose the anchor. Here the
/// target is the change itself: default simplification walks to the commit that
/// actually made it, where `--full-history` would keep the merges that merely
/// carried it — and a merge is a commit `diff-tree` prints nothing for, so
/// asking for more history would answer less often.
///
/// `None` is the honest answer for everything this cannot explain: a deletion,
/// a move under git's similarity threshold, a path renamed by a merge, a
/// shallow clone, a repository with no `HEAD`. The caller must never render any
/// of them as a claim about what happened to the file.
pub fn rename_of(cwd: &Path, path: &str) -> Result<Option<Rename>> {
    let Some((sha, diff)) = last_change(cwd, path)? else {
        return Ok(None);
    };
    let to = rename_target(&diff, path);
    Ok(to.map(|to| Rename {
        to,
        sha: sha.chars().take(12).collect(),
    }))
}

/// Where a *directory* went, when the commit that emptied it recorded its files
/// as renamed into one other directory.
///
/// This is what serves a glob, which [`rename_of`] cannot: `rev-list` answers
/// about a path and has no answer for `src/**`, so the caller asks about the
/// literal prefix instead and this reads the answer back as a directory.
///
/// The same two plumbing calls, and deliberately the same ones: a second way of
/// asking git the same question is a second thing to keep in step.
pub fn directory_rename_of(cwd: &Path, prefix: &str) -> Result<Option<Rename>> {
    let Some((sha, diff)) = last_change(cwd, prefix)? else {
        return Ok(None);
    };
    let to = moved_prefix(&diff, prefix);
    Ok(to.map(|to| Rename {
        to,
        sha: sha.chars().take(12).collect(),
    }))
}

/// The commit that removed `path`, when the last change git records to it is a
/// deletion.
///
/// The other half of the question [`rename_of`] asks, put to the same two
/// plumbing calls and read out of the same record. A deletion is as plainly
/// recorded as a rename — the reader can see the commit, date it and read its
/// message — so it is an answer git gives, and it is not the silence
/// [`rename_of`] returns for a move under the similarity threshold, a shallow
/// clone or a path git never knew.
///
/// Asked after `rename_of` and never instead of it: a commit that removes a file
/// and adds a similar one is recorded as a rename, and the rename is the better
/// answer. `None` here keeps its meaning — git has nothing to say — which is
/// what the caller must go on reporting as a fault.
pub fn deletion_of(cwd: &Path, path: &str) -> Result<Option<String>> {
    let Some((sha, diff)) = last_change(cwd, path)? else {
        return Ok(None);
    };
    Ok(deletes(&diff, path).then(|| sha.chars().take(12).collect()))
}

/// The last commit to touch `prefix`, and the paths under it that commit
/// deleted.
///
/// What serves a glob, exactly as [`directory_rename_of`] does and for the same
/// reason: `rev-list` answers about a path and has no answer for `src/**`, so
/// the caller asks about the literal prefix instead.
///
/// The paths are returned rather than reduced to a yes, and that is the whole
/// difference from [`deletion_of`]. A prefix is not the scope: `src/**/*.rs` asks
/// about `src`, and a commit that deleted `src/notes.md` there says nothing about
/// the scope that died. Only the caller holds the glob, so only the caller can
/// say whether a deleted path is one this scope covered — and reporting on the
/// prefix alone would be a claim git did not make.
pub fn deletions_under(cwd: &Path, prefix: &str) -> Result<Option<(String, Vec<String>)>> {
    let Some((sha, diff)) = last_change(cwd, prefix)? else {
        return Ok(None);
    };
    let under = format!("{prefix}/");
    let deleted: Vec<String> = records(&diff)
        .filter(|(status, src, _)| status.starts_with('D') && src.starts_with(under.as_str()))
        .map(|(_, src, _)| src.to_string())
        .collect();
    Ok(Some((sha.chars().take(12).collect(), deleted)))
}

/// The last commit that touched `path`, and what it changed.
///
/// `rev-list -1 HEAD -- <path>` is that commit. `diff-tree` on it is what says
/// whether the touch was a rename.
///
/// **No pathspec on `diff-tree`**: it would restrict rename detection to the
/// paths named, and the destination is precisely the path we do not know yet.
/// `-r` reaches into subtrees, `-M` detects the rename at all, `--no-commit-id`
/// makes the first record a change rather than the commit name.
fn last_change(cwd: &Path, path: &str) -> Result<Option<(String, String)>> {
    let args = ["rev-list", "-1", "HEAD", "--", path];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Ok(None);
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() {
        return Ok(None);
    }

    let args = [
        "diff-tree",
        "-M",
        "-r",
        "-z",
        "--name-status",
        "--no-commit-id",
        sha.as_str(),
    ];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(Some((
        sha,
        String::from_utf8_lossy(&out.stdout).to_string(),
    )))
}

/// The destination `text` records for `from`, if any.
///
/// Split out and pure because every branch of it is a shape of git's output,
/// and a shape is cheaper to assert on directly than to stage in a repository.
///
/// `--name-status -z` emits NUL-terminated fields: a status, then one path, or
/// two when the status is a rename or a copy. The letter carries a similarity
/// score (`R100`), which is why the test is on the first byte.
fn rename_target(text: &str, from: &str) -> Option<String> {
    for (status, src, dst) in records(text) {
        if status.starts_with('R') && src == from {
            return dst.map(str::to_string);
        }
    }
    None
}

/// The records `--name-status -z` emitted, as a status, a source and the
/// destination a rename or a copy carries.
///
/// One walk for every question asked of a commit, because the alignment is the
/// only difficulty here: a status carries one path, or two when it is `R` or
/// `C`, and a reader that miscounts one record misaligns every record after it —
/// which is how the answer becomes wrong for a path nobody asked about. Output
/// cut mid-record ends the walk, and never panics: git truncated by a broken
/// pipe answers nothing, which is what every caller here already means by
/// `None`.
fn records(text: &str) -> impl Iterator<Item = (&str, &str, Option<&str>)> {
    let mut fields = text.split('\0').filter(|f| !f.is_empty());
    std::iter::from_fn(move || {
        let status = fields.next()?;
        let src = fields.next()?;
        let pair = status.starts_with('R') || status.starts_with('C');
        let dst = match pair {
            true => Some(fields.next()?),
            false => None,
        };
        Some((status, src, dst))
    })
}

/// Whether `text` records `path` as deleted.
///
/// Pure, and split out for the same reason as [`rename_target`]: it is a shape
/// of git's output. `D` is the whole test — a deletion carries one path, and a
/// removal git paired with an addition is an `R` this never sees, because
/// [`rename_of`] is asked first and answers it.
fn deletes(text: &str, path: &str) -> bool {
    records(text).any(|(status, src, _)| status.starts_with('D') && src == path)
}

/// The one directory `text` records every file under `prefix` as moving to.
///
/// Pure, and split out for the same reason as [`rename_target`]: every branch is
/// a shape of git's output.
///
/// **Three ways to answer nothing, and all three are the same answer.** No
/// rename under the prefix at all; sources landing in more than one destination;
/// a rename that also changed a file's name, so the path below the prefix is not
/// carried across. The last is what keeps this from reporting a directory move
/// that did not happen — a commit that moves `a/x` to `b/y` moved a file, and
/// saying `a` became `b` on that evidence would be a claim git did not make.
fn moved_prefix(text: &str, prefix: &str) -> Option<String> {
    let under = format!("{prefix}/");
    let mut found: Option<String> = None;
    for (status, src, dst) in records(text) {
        if !status.starts_with('R') {
            continue;
        }
        let Some(rel) = src.strip_prefix(under.as_str()) else {
            continue;
        };
        let dest = dst
            .and_then(|d| d.strip_suffix(rel))
            .and_then(|d| d.strip_suffix('/'))?;
        match &found {
            None => found = Some(dest.to_string()),
            Some(seen) if seen == dest => {}
            Some(_) => return None,
        }
    }
    found
}

/// Memo for [`is_shallow`], keyed on the working directory.
///
/// The depth of a clone cannot change under a running process, so the question
/// is asked once. Keyed like [`RATIFICATIONS`] and for the same reason: `check`
/// reaches this once per unexplained dead scope, and a corpus with eight of them
/// would otherwise spawn eight processes for an answer that cannot differ.
type ShallowMemo = OnceLock<Mutex<HashMap<PathBuf, bool>>>;
static SHALLOW: ShallowMemo = OnceLock::new();

/// Whether this clone was truncated, so that no history is there to walk.
///
/// **Asked directly, and never inferred from an empty `rev-list`.** An empty
/// result also means a path git genuinely has nothing to say about, and reading
/// the two as one is how "the history is not here" would silently become "the
/// path never moved" — the difference this exists to keep.
///
/// A `rev-parse` that fails is not shallow: the caller is already reporting a
/// dead scope, and inventing a second uncertainty out of a broken git would add
/// a state nobody can act on.
pub fn is_shallow(cwd: &Path) -> bool {
    let memo = SHALLOW.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(cwd) {
            return *hit;
        }
    }
    let answer = output(cwd, &["rev-parse", "--is-shallow-repository"])
        .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "true")
        .unwrap_or(false);
    if let Ok(mut seen) = memo.lock() {
        seen.insert(cwd.to_path_buf(), answer);
    }
    answer
}

/// The commit-message keys an anchor is recorded under, one per kind that
/// carries one.
///
/// The walk, the hash and the signature are one mechanism; what differs is
/// which text the anchor covers, and the key is what says so. An ADR anchors
/// its `constraint`; a spec has no narrower field carrying the authority, so it
/// anchors its body (§3), and a commit claiming `constraint+scope` over a kind
/// that declares no constraint would name a field the file does not have.
pub const ANCHOR_CONSTRAINT: &str = "constraint+scope";
pub const ANCHOR_BODY: &str = "body+scope";

/// The anchor hash a ratification commit recorded for `id`, or `None` when no
/// such commit is reachable.
///
/// `ratified` cannot name the commit: a commit cannot contain its own
/// identifier, so no field written by the single commit `accept` makes could
/// ever hold it (§3). The pointer is the history of the entity's own path
/// instead. Walking back from `HEAD`, the first commit whose subject is
/// `ratify <id>` is the ratification, and the anchor line of its message is the
/// anchor — the copy that matters, because the one in the file is written by
/// whoever writes the file.
///
/// `--full-history` and not the default: path simplification exists to explain
/// a tree's final state and is free to drop a commit that a merge made
/// redundant. Dropping the ratification commit would report a perfectly frozen
/// ADR as unverifiable.
///
/// `None` covers a shallow clone, a rewritten history, a corpus moved between
/// repositories — and a repository with no `HEAD` at all. The caller reports
/// that as unverifiable, never as a divergence.
/// Memo over the lookup below, and it is not premature. Git history does not
/// change under a running process, so the answer is fixed for the life of the
/// invocation — while `check` asks the same question once per ADR and again for
/// every task that ADR bears on. Measured on this repository before it existed:
/// hundreds of `git` spawns and 4.3s for what takes 0.9s without them.
type Memo = OnceLock<Mutex<HashMap<(PathBuf, String), Option<Ratification>>>>;
static RATIFICATIONS: Memo = OnceLock::new();

/// A ratification commit, and the anchor it recorded.
///
/// The commit travels with the hash because the hash alone cannot be trusted:
/// it is only worth as much as the signature on the object carrying it, and
/// checking that signature means knowing which object to ask about
/// (TASK-d31af22248d9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ratification {
    pub sha: String,
    pub anchor: String,
    /// The commit's author date, in seconds since the epoch: the instant a
    /// decision started binding, which is what a rule that spares whatever it
    /// predates compares against (ADR-52bb0da2023a). `None` where the header
    /// would not read, which leaves such a rule without an instant rather than
    /// with a wrong one.
    pub authored: Option<i64>,
    /// The committer date, in seconds since the epoch: what git compares a
    /// key's `valid-before` against, and what `check` compares a `gpg` key's
    /// `valid_before` against itself (ADR-5c6db7a161b8).
    pub committed: Option<i64>,
    /// Which of the two forms carried the anchor (ADR-5e47007a75be): `sha`
    /// names a tag object for a ref and a commit for the walk, and the
    /// signature on each is read by a different git command.
    pub via: Via,
}

/// Where a ratification was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// A tag object at `refs/ank/ratify/<id>`, which `accept` writes since
    /// ADR-5e47007a75be.
    Ref,
    /// A `ratify <id>` commit reached by the walk: an anchor made before that
    /// decision, never rewritten.
    Commit,
}

impl Via {
    /// The word `show`, `find` and `review` print, and the value `--json`
    /// carries.
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Ref => "ref",
            Via::Commit => "commit",
        }
    }

    /// The object a finding names: a ratification commit, or its tag.
    pub fn object(self) -> &'static str {
        match self {
            Via::Ref => "tag",
            Via::Commit => "commit",
        }
    }
}

/// `paths` are the candidate paths of the entity, canonical first. There is
/// more than one while the previous layout is read (§6), and an ADR ratified
/// before the move has its commit on the path it had then.
///
/// They are tried inside this function rather than by the caller, because the
/// memo below is keyed on the entity and not on the path: a caller looping over
/// paths would cache the first miss and never reach the second candidate. That
/// is not hypothetical — it is what happened the moment the second path
/// appeared, and every ratification in this repository read as unverifiable.
pub fn ratification_at(cwd: &Path, id: &str, paths: &[String]) -> Result<Option<Ratification>> {
    let key = (cwd.to_path_buf(), id.to_string());
    let memo = RATIFICATIONS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(&key) {
            return Ok(hit.clone());
        }
    }
    // `paths` is unused now and kept in the signature deliberately: the walk
    // finds a ratification by the subject its own verb wrote, which is a fact
    // about the commit and not about where the entity file sits, so the layout
    // question the argument answers no longer arises. Removing it would move
    // that reasoning out of the caller's sight.
    // **The walk is an accelerator and never the authority.** It is read once
    // and kept for the process, so a commit made after it -- `accept` ratifying
    // and then reading back, a test staging a second ratification -- is not in
    // it. A miss therefore falls back to the search this replaced, which asks
    // git again and answers from the history as it stands now. The fast path
    // carries every ratification that existed when the process started, which is
    // all of them in the case this was written for.
    let mut found = all_ratifications(cwd)?.get(id).cloned();
    if found.is_none() {
        for path in paths {
            found = ratification_uncached(cwd, id, path)?;
            if found.is_some() {
                break;
            }
        }
    }
    if let Ok(mut seen) = memo.lock() {
        seen.insert(key, found.clone());
    }
    Ok(found)
}

/// Every ratification in the history, read in one walk and kept for the process.
///
/// **This replaced a search per entity** (TASK-1b3d7b61dc8f). Each one ran
/// `rev-list --full-history HEAD -- <path>` and then `cat-file commit` on the
/// commits it returned until a subject matched, so a corpus with thirty
/// ratified decisions paid 58 `rev-list` and 113 `cat-file` process starts,
/// measured on this repository with `GIT_TRACE2_EVENT`. One `git log` carrying
/// the subject and the body answers all of them, and the count stops growing
/// with the corpus.
///
/// **The subject is the key, and it is what `accept` writes.** The old search
/// was restricted to the entity's own paths, which was how it found a
/// ratification made before the flat layout; a subject is independent of the
/// path, so the same commit is found without knowing where the file sat.
///
/// `--full-history` here and nowhere else in this file, for the reason the
/// per-entity search gave: the target is one specific commit identified by its
/// subject, and simplification dropping it would lose the anchor.
fn all_ratifications(cwd: &Path) -> Result<HashMap<String, Ratification>> {
    static WALKED: OnceLock<Mutex<HashMap<PathBuf, HashMap<String, Ratification>>>> =
        OnceLock::new();
    let memo = WALKED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(cwd) {
            return Ok(hit.clone());
        }
    }
    // NUL between the fields and two NULs between commits: a subject cannot
    // contain one, and a body ending in a newline is left exactly as git wrote
    // it. `%x00` rather than a text marker, which a commit message could forge.
    // `rev-list` and not `log`: the walker is plumbing and the pretty format is
    // the same machinery, where `log` is the porcelain ADR-9307e5d214a7 refuses
    // by name. `--format` makes `rev-list` print a `commit <sha>` line of its
    // own before each record, which is what the reader below steps past.
    // `%at` rides in the same walk, so the instant a ratification took effect
    // costs no process of its own (ADR-52bb0da2023a).
    //
    // **Kept across processes, under HEAD's commit** (TASK-813700f66d63). The
    // walk was half of a `show` on this repository and was paid again by every
    // reading verb. What a commit reaches never changes, so the commit's own
    // name is the whole key: resolved first, then walked *by that name* and
    // never as `HEAD`, so a HEAD moving between the two questions cannot file
    // one history under the other's name. A HEAD that does not resolve has no
    // key: walked as before, kept nowhere.
    let head = run(cwd, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let ank = cwd.join(".ank");
    if let Some(head) = head.as_deref() {
        if !WALK_AFRESH.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(found) = crate::index::stored_walk(&ank, head).and_then(|t| walk_read(&t)) {
                if let Ok(mut seen) = memo.lock() {
                    seen.insert(cwd.to_path_buf(), found.clone());
                }
                return Ok(found);
            }
        }
    }
    let args = [
        "rev-list",
        "--full-history",
        "--format=%H%x00%at%x00%ct%x00%s%x00%b%x00",
        head.as_deref().unwrap_or("HEAD"),
    ];
    let out = output(cwd, &args)?;
    let walked = out.status.success();
    let mut found: HashMap<String, Ratification> = HashMap::new();
    if out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout);
        // **Three fields per commit, counted, and never a separator between
        // them.** A double NUL to end each record reads perfectly until a
        // commit has no body: `%b` is then empty, the record ends in three NULs,
        // and the split lands one NUL early -- from there every subject is read
        // as a body and every ratification after the first bodyless commit
        // disappears. Measured, and by a test that already existed: an unsigned
        // ratification came back as no ratification at all, which is the one
        // verdict `check` says nothing about.
        //
        // An empty field is a field, so counting is what a separator could not
        // do.
        let fields: Vec<&str> = text.split('\0').collect();
        for record in fields.as_chunks::<5>().0 {
            let sha = record[0];
            // `--format` implies `--pretty`, whose own `commit <sha>` line
            // precedes the format output. `%H` is the last line of this field
            // and is the same object name said twice; reading the header's
            // instead would rest on the two never disagreeing.
            let sha = sha.lines().next_back().unwrap_or_default().trim();
            let authored = record[1].trim().parse::<i64>().ok();
            let committed = record[2].trim().parse::<i64>().ok();
            let Some(id) = record[3].trim().strip_prefix("ratify ") else {
                continue;
            };
            let body = record[4];
            // Newest first, and the newest wins: `rev-list` returned the same
            // order and the search took the first match, so a decision ratified
            // twice answers with the same commit it answered with before.
            if found.contains_key(id) {
                continue;
            }
            // Either key, and read as a key rather than as a prefix: which one a
            // commit carries is a fact about the kind that was ratified, and a
            // reader that knew only one would report every spec unverifiable.
            let anchor = body.lines().find_map(|l| {
                let (key, hash) = l.trim().split_once(": ")?;
                matches!(key, ANCHOR_CONSTRAINT | ANCHOR_BODY).then(|| hash.trim().to_string())
            });
            if let Some(anchor) = anchor {
                found.insert(
                    id.to_string(),
                    Ratification {
                        sha: sha.to_string(),
                        anchor,
                        authored,
                        committed,
                        via: Via::Commit,
                    },
                );
            }
        }
    }
    // Only a walk git completed is kept: a failed one found nothing because it
    // read nothing, and filing that under the commit would be the lie
    // ADR-f3d1dea65d84 names.
    if let (true, Some(head)) = (walked, head.as_deref()) {
        crate::index::store_walk(&ank, head, &walk_written(&found));
    }
    if let Ok(mut seen) = memo.lock() {
        seen.insert(cwd.to_path_buf(), found.clone());
    }
    Ok(found)
}

/// Set by `check`, which takes no shortcut (ADR-1556aaffe0c5): it walks on
/// every run and stores what it found, so a stored walk is never older than
/// the last check.
static WALK_AFRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The walk is made by this process whatever the index holds.
pub fn walk_afresh() {
    WALK_AFRESH.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// What the stored walk opens with. A row of another shape is a miss.
const WALK_FORMAT: &str = "ank-walk 1";

/// The walk as the index keeps it: one line per ratification, tab-separated,
/// `id sha anchor authored committed`, a date that would not read left empty.
/// None of the five can hold a tab or a newline: an identifier, two object
/// names, and two integers.
fn walk_written(found: &HashMap<String, Ratification>) -> String {
    let mut lines: Vec<String> = found
        .iter()
        .map(|(id, r)| {
            let date = |d: Option<i64>| d.map(|d| d.to_string()).unwrap_or_default();
            format!(
                "{id}\t{}\t{}\t{}\t{}",
                r.sha,
                r.anchor,
                date(r.authored),
                date(r.committed)
            )
        })
        .collect();
    lines.sort();
    format!("{WALK_FORMAT}\n{}", lines.join("\n"))
}

/// The stored walk read back, or `None` for anything [`walk_written`] did not
/// write: a miss, and the history is walked.
fn walk_read(text: &str) -> Option<HashMap<String, Ratification>> {
    let mut lines = text.lines();
    if lines.next()? != WALK_FORMAT {
        return None;
    }
    let mut found = HashMap::new();
    for line in lines {
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, sha, anchor, authored, committed] = fields[..] else {
            return None;
        };
        if id.is_empty() || sha.is_empty() || anchor.contains(char::is_whitespace) {
            return None;
        }
        let date = |d: &str| -> Option<Option<i64>> {
            if d.is_empty() {
                Some(None)
            } else {
                d.parse::<i64>().ok().map(Some)
            }
        };
        found.insert(
            id.to_string(),
            Ratification {
                sha: sha.to_string(),
                anchor: anchor.to_string(),
                authored: date(authored)?,
                committed: date(committed)?,
                via: Via::Commit,
            },
        );
    }
    Some(found)
}

/// The commit object of a ratification, out of one batch read for the whole
/// history and kept for the process.
///
/// **One `cat-file --batch` where there was one `cat-file commit` per
/// ratification** (TASK-fc0334201ccf). The caller wants one bit per
/// ratification — whether the commit carries a `gpgsig` header — and asked git
/// for it a process at a time: forty-seven of the sixty-four processes `check`
/// and `review` each started on this repository, forty-seven distinct object
/// names, one per ratification. Forty-seven is not a constant, it is the number
/// of decisions this corpus has ratified, and it goes up with every one.
///
/// The names come from [`all_ratifications`], which has already walked the
/// history and holds every ratification commit there is; the batch is the same
/// shape [`cat_file_batch`] already answers for the coordination plane.
///
/// **A sha the walk does not carry is read on its own, once, and kept.** The
/// walk is read at the first question and is not re-read, so a ratification
/// made after it — `accept` committing and then reading back — is not in it,
/// exactly as [`ratification_at`] describes for the anchor. That fallback
/// cannot go stale in the direction that matters: a commit object is immutable,
/// so a sha that answered once answers the same for ever.
pub fn ratification_object(cwd: &Path, sha: &str) -> Option<String> {
    static READ: OnceLock<Mutex<HashMap<PathBuf, HashMap<String, String>>>> = OnceLock::new();
    let memo = READ.get_or_init(|| Mutex::new(HashMap::new()));
    let known = |seen: &HashMap<PathBuf, HashMap<String, String>>| {
        seen.get(cwd).and_then(|m| m.get(sha)).cloned()
    };
    let warmed = match memo.lock() {
        Ok(seen) => {
            if let Some(hit) = known(&seen) {
                return Some(hit);
            }
            seen.contains_key(cwd)
        }
        Err(_) => false,
    };
    if !warmed {
        // One commit ratifies both halves of a succession, so two entities can
        // name the same object: deduplicated, because a name repeated in the
        // input is bytes git writes twice for an answer already held.
        let mut names: Vec<String> = all_ratifications(cwd)
            .unwrap_or_default()
            .into_values()
            .map(|r| r.sha)
            .collect();
        names.sort();
        names.dedup();
        let batch = cat_file_batch(cwd, &names).unwrap_or_default();
        if let Ok(mut seen) = memo.lock() {
            seen.entry(cwd.to_path_buf()).or_default().extend(batch);
            if let Some(hit) = known(&seen) {
                return Some(hit);
            }
        }
    }
    let object = run(cwd, &["cat-file", "commit", sha]).ok()?;
    if let Ok(mut seen) = memo.lock() {
        seen.entry(cwd.to_path_buf())
            .or_default()
            .insert(sha.to_string(), object.clone());
    }
    Some(object)
}

fn ratification_uncached(cwd: &Path, id: &str, path: &str) -> Result<Option<Ratification>> {
    let subject = format!("ratify {id}");
    let args = ["rev-list", "--full-history", "HEAD", "--", path];
    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Ok(None);
    }
    for sha in String::from_utf8_lossy(&out.stdout).lines() {
        let object = output(cwd, &["cat-file", "commit", sha.trim()])?;
        if !object.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&object.stdout);

        // Headers, one empty line, then the message. The blank line inside an
        // armoured signature is not that separator: every continuation line of
        // a header carries a leading space, so it never reads as empty here.
        // The author header reads `author <name> <email> <epoch> <zone>`, and
        // the epoch is the second field from the right whatever the name holds.
        let authored = text
            .lines()
            .take_while(|l| !l.is_empty())
            .find_map(|l| l.strip_prefix("author "))
            .and_then(|l| l.rsplit(' ').nth(1))
            .and_then(|epoch| epoch.parse::<i64>().ok());
        let committed = text
            .lines()
            .take_while(|l| !l.is_empty())
            .find_map(|l| l.strip_prefix("committer "))
            .and_then(|l| l.rsplit(' ').nth(1))
            .and_then(|epoch| epoch.parse::<i64>().ok());
        let mut lines = text.lines().skip_while(|l| !l.is_empty());
        if lines.next().is_none() {
            continue;
        }
        let message: Vec<&str> = lines.collect();
        if message.first().map(|l| l.trim()) != Some(subject.as_str()) {
            continue;
        }
        // Either key, and read as a key rather than as a prefix: which one a
        // commit carries is a fact about the kind that was ratified, and a
        // reader that knew only one would report every spec unverifiable.
        return Ok(message
            .iter()
            .find_map(|l| {
                let (key, hash) = l.trim().split_once(": ")?;
                matches!(key, ANCHOR_CONSTRAINT | ANCHOR_BODY).then(|| hash.trim().to_string())
            })
            .map(|anchor| Ratification {
                sha: sha.trim().to_string(),
                anchor,
                authored,
                committed,
                via: Via::Commit,
            }));
    }
    Ok(None)
}

/// A ratification tag, read out of the object `refs/ank/ratify/<id>` points
/// at (ADR-5e47007a75be).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatifyTag {
    /// The tag object's name, which the entity file's `anchor:` names.
    pub tag: String,
    /// The id the message's subject names, `ratify <id>`.
    pub id: String,
    /// The anchor line: its key, `constraint+scope` or `body+scope`, and the
    /// hash.
    pub key: String,
    pub anchor: String,
    /// The `supersedes: <id>` line, where the ratification retired one.
    pub supersedes: Option<String>,
    /// The `reanchors: <commit>` line: the `ratify <id>` commit whose anchor
    /// `accept --reanchor` moved into this tag (TASK-4b25843e6151).
    pub reanchors: Option<String>,
    /// The `previous: <hash>` line `accept --rescope` writes: the anchor this
    /// tag replaced (ADR-bb9ccdba9be7).
    pub previous: Option<String>,
    /// The `previous-scope: <glob>` lines beside it, in order: the scope the
    /// previous anchor was taken over, which is what lets `check` recompute
    /// it from the current constraint or body.
    pub previous_scope: Vec<String>,
    /// The `by: <identity>` line: who ran the `accept` that wrote the tag,
    /// the one record of the ratifier a reading cannot stand in for, since
    /// `ank read` leaves a reading too (ADR-ddbe024ca7f2).
    pub by: Option<String>,
    /// The blob the tag points at: the entity file as the ratification wrote
    /// it.
    pub object: String,
    /// The tagger date, in seconds since the epoch: what a key's
    /// `valid_before` is compared against, as a commit's committer date is.
    pub tagged: Option<i64>,
    /// Whether the object carries a signature block at all, the fact git's
    /// answer cannot be trusted to give when it could not run the verifier.
    pub signed: bool,
}

impl RatifyTag {
    /// The same ratification in the shape every reader of the commit walk
    /// already takes.
    pub fn ratification(&self) -> Ratification {
        Ratification {
            sha: self.tag.clone(),
            anchor: self.anchor.clone(),
            authored: self.tagged,
            committed: self.tagged,
            via: Via::Ref,
        }
    }
}

/// Reads a tag object's text as a ratification, or `None` for an object that
/// is not one: another type, no `ratify <id>` subject, no anchor line.
fn parse_ratify_tag(name: &str, kind: &str, body: &[u8]) -> Option<RatifyTag> {
    if kind != "tag" {
        return None;
    }
    let text = String::from_utf8_lossy(body);
    let (headers, message) = text.split_once("\n\n")?;
    // `tagger <name> <email> <epoch> <zone>`: the epoch is the second field
    // from the right whatever the name holds.
    let tagged = headers
        .lines()
        .find_map(|l| l.strip_prefix("tagger "))
        .and_then(|l| l.rsplit(' ').nth(1))
        .and_then(|epoch| epoch.parse::<i64>().ok());
    let object = headers
        .lines()
        .find_map(|l| l.strip_prefix("object "))
        .unwrap_or_default()
        .trim()
        .to_string();
    // The signature is the tail of a tag's message, where git appends it.
    let (message, signed) = match message.find("-----BEGIN ") {
        Some(at) => (&message[..at], true),
        None => (message, false),
    };
    let mut lines = message.lines();
    let id = lines.next()?.trim().strip_prefix("ratify ")?.to_string();
    let mut anchor = None;
    let mut supersedes = None;
    let mut reanchors = None;
    let mut previous = None;
    let mut previous_scope = Vec::new();
    let mut by = None;
    for l in lines {
        let Some((key, value)) = l.trim().split_once(": ") else {
            continue;
        };
        match key {
            ANCHOR_CONSTRAINT | ANCHOR_BODY if anchor.is_none() => {
                anchor = Some((key.to_string(), value.trim().to_string()));
            }
            "supersedes" => supersedes = Some(value.trim().to_string()),
            "reanchors" => reanchors = Some(value.trim().to_string()),
            "previous" => previous = Some(value.trim().to_string()),
            "previous-scope" => previous_scope.push(value.trim().to_string()),
            "by" if by.is_none() => by = Some(value.trim().to_string()),
            _ => {}
        }
    }
    let (key, anchor) = anchor?;
    Some(RatifyTag {
        tag: name.to_string(),
        id,
        key,
        anchor,
        supersedes,
        reanchors,
        previous,
        previous_scope,
        by,
        object,
        tagged,
        signed,
    })
}

/// The tag objects read so far, by object name: `Some` for a ratification,
/// `None` for an object that is not one. Kept for the process and never
/// dropped, because an object never changes under its name; what moves is
/// which object a ref names, and that is [`ank_refs`]' to know.
type RatifyMemo = OnceLock<Mutex<HashMap<PathBuf, HashMap<String, Option<RatifyTag>>>>>;
static RATIFY_TAGS: RatifyMemo = OnceLock::new();

/// Where `reject` anchors a proposal turned down (ADR-0f4248812651), beside
/// `refs/ank/ratify/` and pushed to origin the same way.
pub const REJECT_PREFIX: &str = "refs/ank/reject/";

/// `refs/ank/reject/<id>` for `id`.
pub fn reject_ref(id: &ank_core::EntityId) -> String {
    format!("{REJECT_PREFIX}{id}")
}

/// The ids a rejection ref names, read off the one enumeration of
/// `refs/ank/*` every coordinating verb already makes: no process of its own,
/// so `check` pays nothing per rejected document (ADR-cc65f1388a71).
pub fn rejected_ids(cwd: &Path) -> HashSet<String> {
    ank_refs(cwd)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| r.name.strip_prefix(REJECT_PREFIX).map(str::to_string))
        .collect()
}

/// Every ratification ref, keyed by the id its name carries.
///
/// **No process of its own to list them**: the refs come from [`ank_refs`],
/// the one enumeration of `refs/ank/*` every verb reading the coordination
/// plane already makes, and whose memo is dropped by any command that moves a
/// ref, so a ref `accept` or `update` wrote in this process is read as it now
/// stands. The objects are read in one `cat-file --batch`, and only those not
/// read before (TASK-1b3d7b61dc8f's shape: the readers ask per entity, and a
/// `cat-file tag` per entity would grow with every ratification).
///
/// A ref whose object is not a ratification of the id it is named for is left
/// out: a tag naming another entity in its subject anchors nothing here, and
/// reading it as this one's would let one ratification stand for two.
pub fn ratify_tags(cwd: &Path) -> HashMap<String, RatifyTag> {
    let prefix = crate::claim::RATIFY_PREFIX;
    let named: Vec<(String, String)> = ank_refs(cwd)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let id = r.name.strip_prefix(prefix)?.to_string();
            Some((id, r.object))
        })
        .collect();
    if named.is_empty() {
        return HashMap::new();
    }
    let memo = RATIFY_TAGS.get_or_init(|| Mutex::new(HashMap::new()));
    let unread: Vec<String> = match memo.lock() {
        Ok(seen) => {
            let known = seen.get(cwd);
            named
                .iter()
                .map(|(_, o)| o.clone())
                .filter(|o| !known.is_some_and(|k| k.contains_key(o)))
                .collect()
        }
        Err(_) => named.iter().map(|(_, o)| o.clone()).collect(),
    };
    let mut read: HashMap<String, Option<RatifyTag>> = HashMap::new();
    if !unread.is_empty() {
        let answers = cat_file_batch_raw(cwd, &unread).unwrap_or_default();
        for (object, answer) in unread.iter().zip(answers) {
            let parsed =
                answer.and_then(|(name, kind, body)| parse_ratify_tag(&name, &kind, &body));
            read.insert(object.clone(), parsed);
        }
    }
    let mut found = HashMap::new();
    if let Ok(mut seen) = memo.lock() {
        let known = seen.entry(cwd.to_path_buf()).or_default();
        known.extend(read);
        for (id, object) in &named {
            if let Some(Some(tag)) = known.get(object) {
                if &tag.id == id {
                    found.insert(id.clone(), tag.clone());
                }
            }
        }
    }
    found
}

/// Which form carries the ratification of `id`, read off the two batches and
/// never per entity: a ref first, then the commit walk (ADR-5e47007a75be).
/// For the listings that say so; the readers that judge a ratification go
/// through the entity, which knows which anchor key its kind carries.
pub fn anchor_form(cwd: &Path, id: &str) -> Option<Via> {
    if ratify_tags(cwd).contains_key(id) {
        return Some(Via::Ref);
    }
    all_ratifications(cwd)
        .ok()?
        .contains_key(id)
        .then_some(Via::Commit)
}

/// The ratification tags among `objects`, read in one `cat-file --batch`:
/// what an entity file's `anchor:` names when no ref points at it, so that
/// `check` can name the command restoring the ref and `update` can run it. An
/// object the repository does not hold, or one that is not a ratification tag,
/// is absent from the answer.
pub fn held_ratify_tags(cwd: &Path, objects: &[String]) -> HashMap<String, RatifyTag> {
    let mut found = HashMap::new();
    for (name, kind, body) in cat_file_batch_raw(cwd, objects)
        .unwrap_or_default()
        .into_iter()
        .flatten()
    {
        if let Some(tag) = parse_ratify_tag(&name, &kind, &body) {
            found.insert(name, tag);
        }
    }
    found
}

/// Reads the signature of a ratification tag through `git verify-tag`, as the
/// facts [`signature_of`] gives for a commit, so one classifier judges both
/// (§8).
///
/// `verify-tag` has no `%G?`: what git decided is on its standard error, as
/// gpg's status lines under `--raw` for OpenPGP and as ssh-keygen's sentence
/// for SSH, and it is read here into the same letters. Anything else is `N`,
/// and the caller's own reading of the object decides whether a signature was
/// there to check, exactly as for a commit.
pub fn tag_signature_of(
    cwd: &Path,
    tag: &str,
    allowed_signers: Option<&Path>,
) -> Result<SignatureFacts> {
    let signers = signers_config(allowed_signers);
    let mut args: Vec<&str> = Vec::new();
    if let Some(cfg) = signers.as_deref() {
        args.push("-c");
        args.push(cfg);
    }
    args.extend_from_slice(&["verify-tag", "--raw", tag]);
    let out = output(cwd, &args)?;
    let said =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    Ok(unasked(read_verify_tag(&said), || {
        ratify_tags(cwd).values().any(|t| t.tag == tag && t.signed)
    }))
}

/// git's answer to `verify-tag --raw`, as `%G?` and `%GF` would have said it.
fn read_verify_tag(said: &str) -> SignatureFacts {
    let facts = |status: char, fingerprint: &str| SignatureFacts {
        status,
        fingerprint: fingerprint.to_string(),
    };
    // OpenPGP: gpg's status lines, the ones git itself parses for `%G?`.
    let status_line = |word: &str| {
        said.lines()
            .find_map(|l| l.trim().strip_prefix("[GNUPG:] ")?.strip_prefix(word))
            .map(str::trim)
    };
    if said.contains("[GNUPG:] ") {
        let fingerprint = status_line("VALIDSIG ")
            .and_then(|rest| rest.split_whitespace().next())
            .unwrap_or_default();
        for (word, status) in [
            ("BADSIG ", 'B'),
            ("REVKEYSIG ", 'R'),
            ("EXPKEYSIG ", 'Y'),
            ("EXPSIG ", 'X'),
            ("ERRSIG ", 'E'),
        ] {
            if status_line(word).is_some() {
                return facts(status, fingerprint);
            }
        }
        if status_line("GOODSIG ").is_some() {
            return facts('G', fingerprint);
        }
        return facts('E', fingerprint);
    }
    // SSH: `Good "git" signature for <principal> with <type> key <fp>` when
    // the allowed-signers file matched, the same without `for <principal>`
    // when it did not, which is git's `G` and `U`.
    for line in said.lines() {
        let Some(rest) = line.trim().strip_prefix("Good \"git\" signature ") else {
            continue;
        };
        let fingerprint = rest
            .split_whitespace()
            .find(|w| w.starts_with("SHA256:"))
            .unwrap_or_default();
        let status = if rest.starts_with("for ") { 'G' } else { 'U' };
        return facts(status, fingerprint);
    }
    if said.contains("incorrect signature") || said.contains("Signature verification failed") {
        return facts('B', "");
    }
    facts('N', "")
}

/// What git says about the signature on a commit, before anyone decides what it
/// means.
///
/// Deliberately facts and not a verdict: which keys are allowed to ratify is a
/// question about `.ank/allowed_signers` (§8), and answering it here would put
/// a policy decision inside the plumbing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureFacts {
    /// `%G?`: `G` good, `U` good but untrusted, `E` cannot be checked, `N` no
    /// signature, `B` bad, `X`/`Y` expired signature or key, `R` revoked key.
    pub status: char,
    /// `%GF`: the signing key's fingerprint, empty when there is none to name.
    /// A 40-hex fingerprint under OpenPGP, `SHA256:<base64>` under SSH.
    pub fingerprint: String,
}

/// Reads the signature of `sha`.
///
/// `allowed_signers` is passed to git rather than applied here, and it only
/// bites under `gpg.format = ssh`, which is the only format git checks such a
/// file for. Under OpenPGP git resolves the signature through the keyring and
/// ignores the file entirely — so the caller does that matching itself, which
/// is the whole reason the fingerprint comes back with the status.
///
/// `-c` rather than repository configuration: pointing a repository's
/// `gpg.ssh.allowedSignersFile` at `.ank/` would change how every commit in it
/// verifies, for every tool, to serve one check of ours.
pub fn signature_of(
    cwd: &Path,
    sha: &str,
    allowed_signers: Option<&Path>,
) -> Result<SignatureFacts> {
    let facts = asked_signature_of(cwd, sha, allowed_signers)?;
    Ok(unasked(facts, || {
        ratification_object(cwd, sha).is_some_and(|o| carries_gpgsig(&o))
    }))
}

/// `N` on an object that carries a signature, said as what it is: `E`, a
/// signature this machine could not check (TASK-432f93acc03f).
///
/// **`N` is two states wearing one letter.** git answers it for a commit
/// nobody signed, and also for a signed one whenever gpg could not be run at
/// all -- measured: `gpg.program` naming nothing gives `N` where a keyring
/// without the key gives `E`. The first is a fact about the object, final for
/// as long as the object exists; the second is a fact about this machine, and
/// it stops being true the moment gpg is installed. The cache keeps verdicts
/// under the object and never stores `E` ([`crate::index::Index::remember_signature`]),
/// so saying `E` here is what lets installing gpg change the next answer
/// rather than leaving 293 ratifications reading unchecked until somebody
/// deletes the index, as it did on 2026-11-04. The classifier reads both the
/// same way, as unchecked, so no verdict moves.
///
/// `carries` is asked only for `N`: every other letter already says a
/// signature was there.
fn unasked(facts: SignatureFacts, carries: impl FnOnce() -> bool) -> SignatureFacts {
    if facts.status == 'N' && carries() {
        SignatureFacts {
            status: 'E',
            ..facts
        }
    } else {
        facts
    }
}

/// Whether a commit object carries a `gpgsig` header. Headers stop at the
/// first blank line, so a message quoting `gpgsig` is not a signature.
fn carries_gpgsig(object: &str) -> bool {
    object
        .lines()
        .take_while(|l| !l.is_empty())
        .any(|l| l.starts_with("gpgsig"))
}

/// What git said, before [`unasked`] reads its `N`.
fn asked_signature_of(
    cwd: &Path,
    sha: &str,
    allowed_signers: Option<&Path>,
) -> Result<SignatureFacts> {
    // `rev-list` and not `verify-commit`: the exit code of `verify-commit`
    // collapses "no signature" and "cannot check it" into the same failure,
    // and those two are precisely the states this must keep apart. The
    // placeholders are git's documented pretty-format interface.
    // Forward slashes on Windows. A `-c name=value` pair goes through git's
    // config parser, where a backslash opens an escape sequence, so an absolute
    // Windows path arrives as something other than the path that was meant.
    // Git reads forward slashes on every platform it runs on, and the
    // conversion is guarded because a backslash is an ordinary character in a
    // POSIX filename and rewriting one there would break a path that worked.
    let signers = signers_config(allowed_signers);
    let mut args: Vec<&str> = Vec::new();
    if let Some(cfg) = signers.as_deref() {
        args.push("-c");
        args.push(cfg);
    }
    args.extend_from_slice(&["rev-list", "--max-count=1", "--format=%G?%n%GF", sha]);

    // **Every ratification at once, on the first ask** (TASK-1b3d7b61dc8f).
    // `check` puts this question once per ratified entity, and each call starts
    // git, which starts gpg: 43 processes and 5.9 of the 31.5 seconds git spent
    // on this repository. The shas are known before any of them is asked about
    // -- they are the ratifications the walk above already found -- so one call
    // answers all of them, and what remains is gpg's own work rather than
    // process starts.
    if let Some(facts) = batched(cwd, sha, allowed_signers) {
        return Ok(facts);
    }

    let out = output(cwd, &args)?;
    if !out.status.success() {
        return Err(failed(&args, &out));
    }
    let text = String::from_utf8_lossy(&out.stdout);

    // `--format` implies `--pretty`, whose first line is `commit <sha>`. The
    // two placeholders follow, in order, one per line.
    let mut lines = text.lines().skip(1);
    let status = lines
        .next()
        .and_then(|l| l.trim().chars().next())
        // An empty first placeholder is git declining to say anything about a
        // signature, which is the same thing as there being none.
        .unwrap_or('N');
    let fingerprint = lines.next().unwrap_or_default().trim().to_string();
    Ok(SignatureFacts {
        status,
        fingerprint,
    })
}

/// The signature of every ratification, read in one call and kept for the
/// process.
///
/// `None` when the batch cannot answer for this sha, and the caller then asks
/// about it alone: a commit that is not a ratification is a question this map
/// was never built to answer, and inventing a verdict for it is the one thing a
/// signature check may never do.
///
/// The commits are read back from the `commit <sha>` header rather than from the
/// order they were given, because `--no-walk` sorts by commit date unless told
/// otherwise, and an answer aligned by position would be aligned wrongly.
fn batched(cwd: &Path, sha: &str, allowed_signers: Option<&Path>) -> Option<SignatureFacts> {
    type Facts = HashMap<(PathBuf, String), HashMap<String, SignatureFacts>>;
    static SEEN: OnceLock<Mutex<Facts>> = OnceLock::new();
    let memo = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let signers = allowed_signers
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let key = (cwd.to_path_buf(), signers);
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(&key) {
            return hit.get(sha).cloned();
        }
    }
    let shas: Vec<String> = all_ratifications(cwd)
        .ok()?
        .values()
        .map(|r| r.sha.clone())
        .collect();
    let mut facts: HashMap<String, SignatureFacts> = HashMap::new();
    if !shas.is_empty() {
        let config = signers_config(allowed_signers);
        let mut args: Vec<&str> = Vec::new();
        if let Some(cfg) = config.as_deref() {
            args.push("-c");
            args.push(cfg);
        }
        args.extend_from_slice(&["rev-list", "--no-walk", "--format=%G?%n%GF"]);
        for sha in &shas {
            args.push(sha.as_str());
        }
        if let Ok(out) = output(cwd, &args) {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut lines = text.lines();
                while let Some(header) = lines.next() {
                    let Some(named) = header.strip_prefix("commit ") else {
                        continue;
                    };
                    let status = lines
                        .next()
                        .and_then(|l| l.trim().chars().next())
                        .unwrap_or('N');
                    let fingerprint = lines.next().unwrap_or_default().trim().to_string();
                    facts.insert(
                        named.trim().to_string(),
                        SignatureFacts {
                            status,
                            fingerprint,
                        },
                    );
                }
            }
        }
    }
    let answer = facts.get(sha).cloned();
    if let Ok(mut seen) = memo.lock() {
        seen.insert(key, facts);
    }
    answer
}

/// The `-c` pair that points git at an allowed-signers file, or `None` when
/// there is none to point at.
///
/// One rule for the two callers, and the Windows clause is why it is worth a
/// function rather than a repeated block: a `-c name=value` pair goes through
/// git's config parser, where a backslash opens an escape sequence, so an
/// absolute Windows path arrives as something other than the path that was
/// meant. Git reads forward slashes on every platform it runs on, and the
/// conversion is guarded because a backslash is an ordinary character in a POSIX
/// filename and rewriting one there would break a path that worked.
fn signers_config(allowed_signers: Option<&Path>) -> Option<String> {
    allowed_signers.map(|p| {
        let path = p.display().to_string();
        let path = match cfg!(windows) {
            true => path.replace('\\', "/"),
            false => path,
        };
        format!("gpg.ssh.allowedSignersFile={path}")
    })
}

/// Resolves the default branch (§7): the config value first, then
/// `refs/remotes/origin/HEAD`. If neither answers there is nothing to invent —
/// assuming `main` would be exactly the guess the tool refuses everywhere
/// else — and the error names both missing sources with both fix commands.
///
/// Pure on purpose. The two sources are passed in rather than read here, so
/// the four combinations are testable without a repository and without git. A
/// branch that only exists under some environments is a branch only tested
/// under some environments, which is the hole TASK-dc87e0ecfb6c fell into.
pub fn resolve_default_branch(
    configured: Option<&str>,
    origin_head: Option<&str>,
) -> Result<String> {
    fn named(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    if let Some(branch) = named(configured).or_else(|| named(origin_head)) {
        return Ok(branch.to_string());
    }
    Err(CliError::new(
        ExitCode::Environment,
        "default branch indeterminable (default_branch absent from .ank/config.yml, \
         refs/remotes/origin/HEAD absent)",
    )
    .with_hint(
        "git remote set-head origin -a\n  \
         -> or ank config default_branch <name>",
    ))
}

/// One root per test process, swept by the next run (TASK-553740e7af11).
///
/// At module level and `pub(crate)` rather than inside `mod tests`, because
/// this crate is a binary with a dozen modules that each build a fixture on
/// disk: one of them has to hold the copy, and holding it where the others
/// can name it is the difference between one copy and a dozen.
///
/// **A copy of what `crates/ank-cli/tests/scratch/mod.rs` does**: two
/// crates share a test helper only through a dependency between them, and
/// none is worth adding for thirty lines.
/// Nothing under `src/` can name a module of an integration binary in any
/// case, so the copy lands here rather than there (TASK-ac2ff41162c6).
///
/// The reasoning is written out once, where the original lives, and the
/// property is tested there. In short: a `Drop` cannot run on `SIGKILL`, so
/// the run that cleans up is the next one, and a root's `.owner` lock is
/// free exactly when its owner is gone. `PREFIX` is deliberately the one
/// every other suite in this workspace already uses: one name, so any run
/// collects what any other left, and "what does the workspace leave in the
/// temporary directory" keeps one answer.
#[cfg(test)]
pub(crate) mod scratch {
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;

    const PREFIX: &str = "ank-it-";
    const OWNER: &str = ".owner";
    static HELD: OnceLock<File> = OnceLock::new();

    pub fn dir(what: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let p = root().join(format!("{what}-{}", SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("the root must be writable");
        p
    }

    fn root() -> &'static Path {
        static ROOT: OnceLock<PathBuf> = OnceLock::new();
        ROOT.get_or_init(|| {
            let base = std::env::temp_dir();
            let mine = base.join(format!("{PREFIX}{}", std::process::id()));
            let _ = fs::remove_dir_all(&mine);
            fs::create_dir_all(&mine).expect("the temporary directory must be writable");
            let lock = File::create(mine.join(OWNER)).expect("the root takes its own lock");
            lock.try_lock()
                .expect("a fresh root cannot already be held");
            let _ = HELD.set(lock);
            sweep(&base, &mine);
            mine
        })
        .as_path()
    }

    fn sweep(base: &Path, mine: &Path) {
        let Ok(entries) = fs::read_dir(base) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let named = p
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(PREFIX));
            if p == mine || !named || !p.is_dir() {
                continue;
            }
            let Ok(file) = File::options().read(true).write(true).open(p.join(OWNER)) else {
                continue;
            };
            if file.try_lock().is_ok() {
                let _ = file.unlock();
                drop(file);
                let _ = fs::remove_dir_all(&p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `no_remote_verb_is_allowed_while_the_spec_says_level_1_is_unimplemented`
    // stood here and did its job: it failed the day level 1 landed, naming what
    // the same change owed the specification (TASK-83d6eefdb36e). §7 no longer
    // says level 1 is unimplemented, so the sentence it guarded is gone and the
    // guard goes with it (TASK-82c3341502c1). A negative test kept past the
    // absence it describes asserts the opposite of what is true.

    struct Temp(PathBuf);

    impl Temp {
        /// A real repository on a known branch. Git's default branch name
        /// varies with the version and the user's config, so a test that
        /// relies on it passes or fails depending on who runs it; `-b` has
        /// existed since 2.28, well below our floor.
        fn new_repo() -> Temp {
            let t = Temp(scratch::dir("git-repo"));
            t.porcelain(&["init", "-q", "-b", "main"]);
            // The CI runners carry no identity, and commit refuses without
            // one. autocrlf is pinned so that the content read back on Windows
            // is the content committed, whatever the machine's global config.
            t.porcelain(&["config", "user.email", "test@ank.local"]);
            t.porcelain(&["config", "user.name", "Test"]);
            t.porcelain(&["config", "core.autocrlf", "false"]);
            // Signing off at creation, not at each commit (TASK-40a972e98a9a).
            t.porcelain(&["config", "commit.gpgsign", "false"]);
            t.porcelain(&["config", "tag.gpgsign", "false"]);
            // Maintenance off, because git is otherwise free to repack a
            // fixture between two reads of it (TASK-fc6bef21e268).
            t.porcelain(&["config", "gc.auto", "0"]);
            t.porcelain(&["config", "maintenance.auto", "false"]);
            t
        }

        /// Porcelain is forbidden to the tool (ADR-9307e5d214a7), not to the
        /// harness that builds the fixture: `init` and `commit` have no
        /// plumbing equivalent worth rewriting here.
        fn porcelain(&self, args: &[&str]) {
            let st = Command::new("git")
                .current_dir(&self.0)
                .args(args)
                .status()
                .expect("git must be installed: it is a hard dependency");
            assert!(st.success(), "git {args:?}");
        }

        /// Writes a file, commits it, and returns the commit.
        fn commit(&self, path: &str, content: &str) -> String {
            let full = self.0.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, content).unwrap();
            self.porcelain(&["add", "-A"]);
            self.porcelain(&["commit", "-qm", "step"]);
            run(&self.0, &["rev-parse", "HEAD"]).unwrap()
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ank_refs_are_enumerated_and_their_absence_is_an_empty_list() {
        let t = Temp::new_repo();
        assert_eq!(
            ank_refs(&t.0).unwrap(),
            vec![],
            "a repository with no ank ref is the nominal case, not an error"
        );

        let sha = t.commit(".ank/tasks/TASK-000000000001.md", "task\n");
        run(
            &t.0,
            &["update-ref", "refs/ank/claims/TASK-000000000001", &sha],
        )
        .unwrap();

        let refs = ank_refs(&t.0).unwrap();
        assert_eq!(refs.len(), 1, "{refs:?}");
        assert_eq!(refs[0].name, "refs/ank/claims/TASK-000000000001");
        assert_eq!(refs[0].object, sha);

        // A ref outside the namespace is not swept up with them.
        run(&t.0, &["update-ref", "refs/heads/other", &sha]).unwrap();
        assert_eq!(ank_refs(&t.0).unwrap().len(), 1);
    }

    /// The batch is fed the namespaces asked for and nothing else
    /// (TASK-dd3ab6cb2dcc): a proof record is not moved, let alone parsed, for a
    /// caller that only asks who holds what -- and the memo, having served that
    /// caller, still answers a wider question correctly.
    #[test]
    fn ank_records_reads_only_the_namespaces_asked_for() {
        let t = Temp::new_repo();
        let blob = |text: &str| {
            let out = output_with_stdin(&t.0, &["hash-object", "-w", "--stdin"], text.as_bytes())
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let claim = blob("state: claim\n");
        let proof = blob("state: proof\n");
        let mirrored = blob("state: mirrored\n");
        run(
            &t.0,
            &["update-ref", "refs/ank/claims/TASK-000000000001", &claim],
        )
        .unwrap();
        run(
            &t.0,
            &["update-ref", "refs/ank/proof/TASK-000000000001", &proof],
        )
        .unwrap();
        run(
            &t.0,
            &[
                "update-ref",
                "refs/ank/watch/origin/claims/TASK-000000000002",
                &mirrored,
            ],
        )
        .unwrap();

        let (refs, records) = ank_records(&t.0, Namespaces::CLAIMS).unwrap();
        assert_eq!(
            refs.len(),
            3,
            "the enumeration is the whole namespace: {refs:?}"
        );
        assert!(records.contains_key(&claim), "{records:?}");
        assert!(
            !records.contains_key(&proof),
            "a proof object is not read for the claims namespace: {records:?}"
        );
        assert!(!records.contains_key(&mirrored), "{records:?}");

        let (_, records) = ank_records(&t.0, Namespaces::CLAIMS | Namespaces::PROOF).unwrap();
        assert!(records.contains_key(&claim), "{records:?}");
        assert!(
            records.contains_key(&proof),
            "a proof object is read once the proof namespace is asked for: {records:?}"
        );
        assert!(!records.contains_key(&mirrored), "{records:?}");

        // Narrower again after wider: what the memo already holds is not handed
        // to a caller that did not ask for it.
        let (_, records) = ank_records(&t.0, Namespaces::CLAIMS).unwrap();
        assert!(!records.contains_key(&proof), "{records:?}");

        let (_, records) = ank_records(&t.0, Namespaces::MIRROR_CLAIMS).unwrap();
        assert_eq!(records.len(), 1, "{records:?}");
        assert!(records.contains_key(&mirrored), "{records:?}");
    }

    #[test]
    fn the_current_branch_is_read_and_a_detached_head_answers_none() {
        let t = Temp::new_repo();
        assert_eq!(
            current_branch(&t.0).unwrap().as_deref(),
            Some("main"),
            "readable before the first commit: HEAD is symbolic from the start"
        );

        let sha = t.commit("a.txt", "a\n");
        run(&t.0, &["update-ref", "--no-deref", "HEAD", &sha]).unwrap();
        assert_eq!(
            current_branch(&t.0).unwrap(),
            None,
            "detached HEAD is an answer, not a failure"
        );
    }

    #[test]
    fn origin_head_is_read_and_its_absence_answers_none() {
        let t = Temp::new_repo();
        assert_eq!(
            origin_head(&t.0).unwrap(),
            None,
            "level 0 has no remote at all"
        );

        let sha = t.commit("a.txt", "a\n");
        run(&t.0, &["update-ref", "refs/remotes/origin/main", &sha]).unwrap();
        run(
            &t.0,
            &["symbolic-ref", ORIGIN_HEAD, "refs/remotes/origin/main"],
        )
        .unwrap();
        assert_eq!(origin_head(&t.0).unwrap().as_deref(), Some("main"));
    }

    #[test]
    fn reachability_reads_the_two_answers_of_merge_base() {
        let t = Temp::new_repo();
        let first = t.commit("a.txt", "a\n");
        let second = t.commit("a.txt", "b\n");

        assert!(is_ancestor(&t.0, &first, &second).unwrap());
        assert!(
            !is_ancestor(&t.0, &second, &first).unwrap(),
            "exit 1 is the answer no, not a failure"
        );

        let err = is_ancestor(&t.0, "no-such-rev", &second).unwrap_err();
        assert_eq!(
            err.code,
            ExitCode::Environment,
            "an unknown revision is an environment error"
        );
        assert!(err.hint.is_some());
    }

    #[test]
    fn a_file_is_read_as_the_branch_carries_it_not_as_the_tree_holds_it() {
        let t = Temp::new_repo();
        let path = ".ank/tasks/TASK-000000000001.md";
        t.commit(path, "status: done\n");

        // The working tree moves on; the branch does not. This is the whole
        // point of the primitive: the pruning predicate asks the branch.
        std::fs::write(t.0.join(path), "status: open\n").unwrap();
        assert_eq!(
            file_at(&t.0, "main", path).unwrap().as_deref(),
            Some("status: done\n")
        );

        assert_eq!(
            file_at(&t.0, "main", ".ank/tasks/TASK-000000000002.md").unwrap(),
            None,
            "a path absent from the revision is an absence, not an error"
        );

        let err = file_at(&t.0, "no-such-branch", path).unwrap_err();
        assert_eq!(
            err.code,
            ExitCode::Environment,
            "an unresolvable branch must not read as an absent file"
        );
        assert!(err.hint.is_some());
    }

    /// Several directories of one revision are listed in one batch, answered in
    /// the order asked, with an absent path and a file each answering `None`.
    #[test]
    fn trees_are_listed_in_the_order_asked_and_what_is_no_directory_is_none() {
        let t = Temp::new_repo();
        t.commit(".ank/entities/TASK-000000000001.md", "status: done\n");
        t.commit(".ank/entities/nested/kept.md", "deeper\n");
        t.commit(".ank/adr/ADR-000000000001.md", "a decision\n");
        let blob = |text: &str| {
            let out =
                output_with_stdin(&t.0, &["hash-object", "--stdin"], text.as_bytes()).unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };

        let asked = [
            ".ank/entities".to_string(),
            ".ank/tasks".to_string(),
            ".ank/adr".to_string(),
            ".ank/adr/ADR-000000000001.md".to_string(),
        ];
        let listed = trees_at(&t.0, "main", &asked).unwrap();
        assert_eq!(listed.len(), 4, "one answer per path asked: {listed:?}");

        let entities = listed[0]
            .as_ref()
            .expect(".ank/entities is a directory at main");
        let files: Vec<(&str, &str)> = entities
            .iter()
            .filter(|e| e.is_blob())
            .map(|e| (e.name.as_str(), e.object.as_str()))
            .collect();
        let done = blob("status: done\n");
        assert_eq!(files, vec![("TASK-000000000001.md", done.as_str())]);
        assert!(
            entities.iter().any(|e| e.name == "nested" && !e.is_blob()),
            "a subdirectory is listed and is not a blob: {entities:?}"
        );
        assert_eq!(listed[1], None, "a directory the revision lacks is None");
        let decision = blob("a decision\n");
        assert_eq!(
            listed[2].as_deref(),
            Some(
                &[TreeEntry {
                    mode: "100644".to_string(),
                    object: decision,
                    name: "ADR-000000000001.md".to_string(),
                }][..]
            )
        );
        assert_eq!(listed[3], None, "a file is not a directory to list");

        let err = trees_at(&t.0, "no-such-branch", &asked).unwrap_err();
        assert_eq!(err.code, ExitCode::Environment);
    }

    #[test]
    fn the_default_branch_resolves_from_two_sources_and_invents_nothing() {
        assert_eq!(
            resolve_default_branch(Some("trunk"), None).unwrap(),
            "trunk"
        );
        assert_eq!(resolve_default_branch(None, Some("main")).unwrap(), "main");
        assert_eq!(
            resolve_default_branch(Some("trunk"), Some("main")).unwrap(),
            "trunk",
            "the config wins: it is the explicit statement"
        );
        assert_eq!(
            resolve_default_branch(Some("  "), Some("main")).unwrap(),
            "main",
            "a blank value is an absence, not a branch"
        );

        let err = resolve_default_branch(None, None).unwrap_err();
        assert_eq!(err.code, ExitCode::Environment);
        assert!(err.message.contains("default_branch"), "{}", err.message);
        assert!(
            err.message.contains("refs/remotes/origin/HEAD"),
            "{}",
            err.message
        );

        let hint = err.hint.clone().unwrap();
        assert!(hint.contains("git remote set-head origin -a"), "{hint}");
        // The second fix names the command, not the file to open: telling an
        // agent to edit .ank/config.yml is the tool instructing it to do what
        // ADR-3c8d94a0bbe0 forbids (ADR-e64dfaafd578).
        assert!(hint.contains("ank config default_branch <name>"), "{hint}");
        assert!(
            !hint.contains(".ank/config.yml"),
            "the hint still points at the file: {hint}"
        );

        // Rendered, the two fixes come out as two arrow lines, as in §7.
        let rendered = err.render();
        assert_eq!(
            rendered
                .lines()
                .filter(|l| l.trim_start().starts_with("->"))
                .count(),
            2,
            "{rendered}"
        );
    }

    #[test]
    fn version_is_parsed_with_its_distribution_suffixes() {
        assert_eq!(parse_version("git version 2.43.0"), Some((2, 43)));
        assert_eq!(parse_version("git version 2.43.0.windows.1"), Some((2, 43)));
        assert_eq!(
            parse_version("git version 2.34.1 (Apple Git-141)"),
            Some((2, 34))
        );
        assert_eq!(parse_version("git version 3.0.0"), Some((3, 0)));
        assert_eq!(parse_version("not a version"), None);
    }

    #[test]
    fn the_version_floor_is_refused_with_code_9_and_the_link() {
        let err = check_version((2, 33)).unwrap_err();
        assert_eq!(err.code, ExitCode::Environment);
        assert!(err.message.contains("2.33"), "{}", err.message);
        assert!(err.message.contains("2.34"), "{}", err.message);
        assert_eq!(err.hint.as_deref(), Some(INSTALL_URL));

        assert!(check_version((2, 34)).is_ok(), "the floor is inclusive");
        assert!(check_version((2, 45)).is_ok());
    }

    #[test]
    fn outside_a_git_repository_exits_with_code_9_and_git_init() {
        let dir = scratch::dir("git-nogit");
        // A temporary directory may itself sit under a git repository; we only
        // assert when it does not, otherwise the assertion would be wrong.
        if toplevel(&dir).is_err() {
            let err = toplevel(&dir).unwrap_err();
            assert_eq!(err.code, ExitCode::Environment);
            assert_eq!(err.hint.as_deref(), Some("git init"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The four combinations, without building two repositories on disk
    /// (TASK-2f01baf94632).
    ///
    /// Pure for the reason `resolve_default_branch` is: a decision that only
    /// exists inside a fixture is a decision tested under one layout, and the
    /// interesting cases here are the ones nobody sets up by accident.
    #[test]
    fn crossing_a_repository_boundary_is_decided_from_the_two_common_dirs() {
        let a = Path::new("/w/outer/.git");
        let b = Path::new("/w/outer/inner/.git");

        assert!(
            crosses_repository(Some(b), Some(a)),
            "standing in the inner repository with the corpus resolved in the \
             outer one is the whole finding"
        );
        assert!(
            !crosses_repository(Some(a), Some(a)),
            "one repository, whichever subdirectory the caller stands in"
        );
        assert!(
            crosses_repository(None, Some(a)),
            "no repository here and refs over there is the same parting"
        );
        assert!(
            !crosses_repository(Some(a), None),
            "a corpus outside any repository is ensure_usable's code 9, and \
             saying it twice helps nobody"
        );
        assert!(!crosses_repository(None, None));
    }

    /// Two worktrees of one repository are one repository.
    ///
    /// This is why the comparison is on the common directory and not on the
    /// toplevel: a linked worktree has a toplevel of its own, so a toplevel
    /// comparison would warn about a layout where the refs are in fact shared —
    /// and a warning that fires when nothing is wrong is a warning nobody reads
    /// the day something is.
    #[test]
    fn a_linked_worktree_shares_its_common_dir_with_the_checkout_that_made_it() {
        let dir = scratch::dir("git-common");
        let main = dir.join("main");
        std::fs::create_dir_all(&main).unwrap();

        let git = |cwd: &Path, args: &[&str]| {
            Command::new("git")
                .current_dir(cwd)
                .args(args)
                .output()
                .expect("git is a hard dependency")
        };
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["config", "user.email", "t@ank.local"]);
        git(&main, &["config", "user.name", "T"]);
        // Signing off at creation, not at each commit (TASK-40a972e98a9a).
        git(&main, &["config", "commit.gpgsign", "false"]);
        git(&main, &["config", "tag.gpgsign", "false"]);
        // Maintenance off (TASK-fc6bef21e268), here as everywhere a fixture
        // runs `git init`.
        git(&main, &["config", "gc.auto", "0"]);
        git(&main, &["config", "maintenance.auto", "false"]);
        std::fs::write(main.join("seed.txt"), "x").unwrap();
        git(&main, &["add", "-A"]);
        git(&main, &["commit", "-qm", "s"]);
        let wt = dir.join("wt");
        git(
            &main,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "side"],
        );

        let from_main = common_dir(&main);
        let from_wt = common_dir(&wt);
        assert!(from_main.is_some() && from_wt.is_some(), "both resolved");
        assert_eq!(
            from_main, from_wt,
            "a linked worktree shares refs/ with the checkout that made it, so \
             it must not read as a second repository"
        );
        assert!(!crosses_repository(
            from_wt.as_deref(),
            from_main.as_deref()
        ));

        // And a repository nested inside another does read as a second one.
        let inner = main.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        git(&inner, &["init", "-q", "-b", "main"]);
        git(&inner, &["config", "commit.gpgsign", "false"]);
        git(&inner, &["config", "tag.gpgsign", "false"]);
        git(&inner, &["config", "gc.auto", "0"]);
        git(&inner, &["config", "maintenance.auto", "false"]);
        let from_inner = common_dir(&inner);
        assert!(from_inner.is_some());
        assert_ne!(from_inner, from_main);
        assert!(crosses_repository(
            from_inner.as_deref(),
            from_main.as_deref()
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // -----------------------------------------------------------------------
    // Rename detection (ADR-3094538d831e)
    // -----------------------------------------------------------------------

    /// The shapes of `--name-status -z`, asserted on the bytes rather than
    /// staged in a repository.
    ///
    /// Every branch here is a way for the parser to lose its place: a rename it
    /// must skip past to reach the one asked about, a status with one field
    /// where the record before it had two, and a truncated tail that a
    /// `next().unwrap()` would have panicked on.
    #[test]
    fn a_rename_record_is_read_by_its_source_and_the_others_are_stepped_over() {
        let two_field = "M\0a.rs\0R100\0old.rs\0new.rs\0A\0z.rs\0";
        assert_eq!(
            rename_target(two_field, "old.rs"),
            Some("new.rs".to_string()),
            "the rename is found past a status carrying one path"
        );
        assert_eq!(
            rename_target(two_field, "a.rs"),
            None,
            "a path that was modified was not renamed, and saying otherwise \
             would put a file where it never went"
        );
        assert_eq!(
            rename_target("R100\0first.rs\0moved.rs\0R80\0old.rs\0new.rs\0", "old.rs"),
            Some("new.rs".to_string()),
            "a rename record must be stepped over as two fields, not one"
        );
        // A copy is `C` and carries two paths like a rename does. The source
        // survives a copy, so it can never be what killed a scope — but a
        // parser that read it as one field would misalign every record after
        // it, which is how the answer becomes wrong for a different path.
        assert_eq!(
            rename_target("C100\0kept.rs\0copy.rs\0R100\0old.rs\0new.rs\0", "old.rs"),
            Some("new.rs".to_string())
        );
        assert_eq!(rename_target("C100\0kept.rs\0copy.rs\0", "kept.rs"), None);
        assert_eq!(rename_target("", "old.rs"), None);
        assert_eq!(
            rename_target("R100\0old.rs\0", "old.rs"),
            None,
            "output cut mid-record answers nothing, and must not panic"
        );
    }

    #[test]
    fn a_renamed_path_names_where_it_went_and_a_deleted_one_names_nothing() {
        let t = Temp::new_repo();
        t.commit("src/old.rs", "fn main() {}\n// enough body to be similar\n");

        // Through git's own rename detection and not a hand-written record:
        // what is under test is whether `-M` fires on a real commit, which is
        // the one thing a parser test cannot say.
        std::fs::rename(t.0.join("src/old.rs"), t.0.join("src/new.rs")).unwrap();
        t.porcelain(&["add", "-A"]);
        t.porcelain(&["commit", "-qm", "move it"]);
        let sha = run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        let moved = rename_of(&t.0, "src/old.rs").unwrap().expect("git saw it");
        assert_eq!(moved.to, "src/new.rs");
        assert!(
            sha.starts_with(&moved.sha),
            "the commit named must be the one that moved it: {} is not a \
             prefix of {sha}",
            moved.sha
        );

        // A deletion is the case the caller must render as nothing at all.
        t.commit("src/gone.rs", "fn gone() {}\n");
        std::fs::remove_file(t.0.join("src/gone.rs")).unwrap();
        t.porcelain(&["add", "-A"]);
        t.porcelain(&["commit", "-qm", "delete it"]);
        assert_eq!(
            rename_of(&t.0, "src/gone.rs").unwrap(),
            None,
            "a deleted file went nowhere, and no rename may be invented for it"
        );

        // A path that never existed is the third silence, and it must not be an
        // error: a scope can be a typo, and `check` reports that as it is.
        assert_eq!(rename_of(&t.0, "src/never.rs").unwrap(), None);
    }

    /// A repository with no commit at all: `rev-list HEAD` fails, and the
    /// answer is silence rather than the environment error `run` would raise.
    #[test]
    fn a_repository_with_no_head_answers_nothing_rather_than_failing() {
        let t = Temp::new_repo();
        assert_eq!(rename_of(&t.0, "src/old.rs").unwrap(), None);
        assert_eq!(deletion_of(&t.0, "src/old.rs").unwrap(), None);
        assert_eq!(deletions_under(&t.0, "src").unwrap(), None);
    }

    /// The record a deletion is read out of, and the two it must not be read out
    /// of: a modification and the source of a rename both name a path that is
    /// still somewhere.
    #[test]
    fn a_deletion_is_read_by_its_path_and_a_path_still_somewhere_is_not_one() {
        let text = "M\0a.rs\0D\0gone.rs\0R100\0old.rs\0new.rs\0D\0also.rs\0";
        assert!(deletes(text, "gone.rs"));
        assert!(
            deletes(text, "also.rs"),
            "a deletion past a rename must be found, so the two-path record is \
             stepped over as two"
        );
        assert!(!deletes(text, "a.rs"), "a modified file was not deleted");
        assert!(
            !deletes(text, "old.rs"),
            "the source of a rename is somewhere, and calling it deleted would \
             lose the place the reader can follow"
        );
        assert!(!deletes("", "gone.rs"));
        assert!(
            !deletes("D\0", "gone.rs"),
            "output cut mid-record answers nothing, and must not panic"
        );
    }

    /// The commit that removed a path, on a real deletion and on the two
    /// silences: a path git never knew, and a path that moved.
    #[test]
    fn a_deleted_path_names_the_commit_that_removed_it_and_a_moved_one_does_not() {
        let t = Temp::new_repo();
        t.commit("src/gone.rs", "fn gone() {}\n");
        t.commit("src/kept.rs", "fn kept() {}\n");
        std::fs::remove_file(t.0.join("src/gone.rs")).unwrap();
        t.porcelain(&["add", "-A"]);
        t.porcelain(&["commit", "-qm", "delete it"]);
        let sha = run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        let removed = deletion_of(&t.0, "src/gone.rs")
            .unwrap()
            .expect("git records the deletion");
        assert!(
            sha.starts_with(&removed),
            "the commit named must be the one that removed it: {removed} is not \
             a prefix of {sha}"
        );
        assert_eq!(
            deletion_of(&t.0, "src/kept.rs").unwrap(),
            None,
            "a file that is still there was not deleted"
        );
        assert_eq!(
            deletion_of(&t.0, "src/never.rs").unwrap(),
            None,
            "a path git never knew is the silence the caller reports as a fault"
        );

        // A rename is recorded as one record and never as a deletion, so the
        // caller that asks for the rename first is never contradicted here.
        std::fs::rename(t.0.join("src/kept.rs"), t.0.join("src/moved.rs")).unwrap();
        t.porcelain(&["add", "-A"]);
        t.porcelain(&["commit", "-qm", "move it"]);
        assert_eq!(deletion_of(&t.0, "src/kept.rs").unwrap(), None);
    }

    /// The directory question, which serves a glob: the paths a commit deleted
    /// under a prefix, for the caller to confront with the glob it holds.
    #[test]
    fn the_paths_a_commit_deleted_under_a_prefix_are_returned_for_the_caller_to_filter() {
        let t = Temp::new_repo();
        t.commit("tools/hook.sh", "#!/bin/sh\n");
        t.commit("tools/notes.md", "# notes\n");
        std::fs::remove_dir_all(t.0.join("tools")).unwrap();
        t.porcelain(&["add", "-A"]);
        t.porcelain(&["commit", "-qm", "remove the directory"]);
        let sha = run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        let (named, deleted) = deletions_under(&t.0, "tools")
            .unwrap()
            .expect("git records the commit that touched the prefix");
        assert!(sha.starts_with(&named), "{named} is not a prefix of {sha}");
        assert_eq!(
            deleted,
            vec!["tools/hook.sh".to_string(), "tools/notes.md".to_string()],
            "every path deleted under the prefix is returned, because only the \
             caller knows which of them the glob matched"
        );

        // A prefix git never knew, and one whose last commit deleted nothing:
        // the second is the case that would let a claim be made about a
        // directory that is still there.
        assert_eq!(deletions_under(&t.0, "absent").unwrap(), None);
        t.commit("src/lib.rs", "// x\n");
        let (_, none) = deletions_under(&t.0, "src").unwrap().expect("a commit");
        assert!(
            none.is_empty(),
            "a commit that added a file under the prefix deleted nothing: {none:?}"
        );
    }

    /// Nothing to narrow by is the whole history, which is the walk this verb
    /// always performed.
    #[test]
    fn nothing_asked_narrows_nothing() {
        assert_eq!(narrowing(&[]), None);
    }

    /// An ancestor subsumes what is beneath it, and a name that merely shares
    /// its letters is not beneath it.
    ///
    /// `a-b` is the case a single comparison against the last kept path gets
    /// wrong: sorted, it arrives between `a` and `a/c`, and dropping it would
    /// lose a dead scope its explanation for the sake of a shorter command
    /// line.
    #[test]
    fn an_ancestor_subsumes_its_descendants_and_nothing_else() {
        let asked: Vec<String> = ["a/c", "a-b", "a", "a/c/d", "ab"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            narrowing(&asked),
            Some(vec![
                ":(literal)a".to_string(),
                ":(literal)a-b".to_string(),
                ":(literal)ab".to_string(),
            ])
        );
    }

    /// The magic is literal, because the question the caller will ask is: a
    /// scope that never reduced to a directory names a path git never had, and
    /// git's default globbing would answer about files it does have.
    #[test]
    fn a_pathspec_is_literal() {
        let asked = vec!["*.rs".to_string()];
        assert_eq!(narrowing(&asked), Some(vec![":(literal)*.rs".to_string()]));
    }

    /// Past the budget the walk is wide again. A corpus with hundreds of dead
    /// scopes in unrelated directories is where the narrowing pays least and
    /// where the argument list grows long enough to be refused, so the answer
    /// is the walk that always worked rather than one that will not start.
    #[test]
    fn a_command_line_too_long_walks_everything() {
        let asked: Vec<String> = (0..1000).map(|n| format!("crates/pkg{n}/src")).collect();
        assert_eq!(narrowing(&asked), None);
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
        let t = Temp::new_repo();
        assert_unmaintained(&t.0);
    }
}
