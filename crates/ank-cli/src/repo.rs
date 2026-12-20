//! Repository discovery (§6).
//!
//! An agent is launched in an arbitrary subdirectory of the tree: resolution
//! walks up to the first `.ank/`, the way git does for `.git`.
//! `--repo <path>` short-circuits the walk without ever contradicting it —
//! the given path must contain a `.ank/`.
//!
//! Resolving the corpus is also where its schema is looked at, because it is
//! the one property of a corpus a binary must know before it reads a single
//! entity: a file written under a schema this build does not know is not read,
//! and every listing verb then answers as if it were not there.

use crate::cli::CliError;
use crate::config::Config;
use crate::store::Store;
use ank_contract::ExitCode;
use ank_core::{EntityId, SCHEMA_VERSION};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const ANK_DIR: &str = ".ank";

pub type Result<T> = std::result::Result<T, CliError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// The directory containing `.ank/`: where the corpus lives, and the
    /// repository whose refs carry its claims and its proofs
    /// (ADR-9e56318631f3).
    pub corpus: PathBuf,
    /// The `.ank/` directory itself.
    pub ank: PathBuf,
    /// The tree the corpus is anchored to: where a scope glob is confronted,
    /// where a path argument is resolved, where a verifier runs, and where a
    /// `commit:` proof is looked up (ADR-9e56318631f3).
    ///
    /// Equal to `corpus` unless the caller named it with `--worktree`, which is
    /// the nominal layout and the one every corpus written before this field
    /// existed is in.
    pub worktree: PathBuf,
}

impl Repo {
    fn at(corpus: PathBuf) -> Repo {
        let ank = corpus.join(ANK_DIR);
        let worktree = corpus.clone();
        Repo {
            corpus,
            ank,
            worktree,
        }
    }

    /// The same corpus, anchored to a tree the caller named.
    ///
    /// **Never derived.** `--repo` alone leaves the two roots equal, which is
    /// what keeps the layout §6 describes as usable actually usable: a single
    /// `.ank/` above several checkouts, with scopes written `repoA/src/**`, is
    /// a corpus whose work tree is its own directory. A rule reading the work
    /// tree off the caller's current directory would kill that layout without
    /// anybody deciding to.
    fn anchored(self, worktree: PathBuf) -> Repo {
        Repo { worktree, ..self }
    }

    pub fn config_path(&self) -> PathBuf {
        self.ank.join("config.yml")
    }
}

fn missing(from: &Path) -> CliError {
    CliError::new(
        ExitCode::Generic,
        format!("no {ANK_DIR}/ found from {}", from.display()),
    )
    .with_hint("ank init")
}

/// Walks up from `start` to the first directory containing `.ank/`.
pub fn discover(start: &Path) -> Result<Repo> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(ANK_DIR).is_dir() {
            return Ok(Repo::at(dir.to_path_buf()));
        }
        cur = dir.parent();
    }
    Err(missing(start))
}

/// Explicit resolution through `--repo`. Accepts the directory containing
/// `.ank/`, or the `.ank/` itself — being off by one level is the most likely
/// mistake, and refusing it would gain nothing.
pub fn at(path: &Path) -> Result<Repo> {
    if path.join(ANK_DIR).is_dir() {
        return Ok(Repo::at(path.to_path_buf()));
    }
    if path.file_name().and_then(|n| n.to_str()) == Some(ANK_DIR) && path.is_dir() {
        if let Some(parent) = path.parent() {
            return Ok(Repo::at(parent.to_path_buf()));
        }
    }
    Err(missing(path))
}

/// Full resolution: `--repo` if given, otherwise the walk up from the current
/// directory, then the anchor `--worktree` named if it named one.
///
/// The two flags answer two questions and neither implies the other
/// (ADR-9e56318631f3): `--repo` says which corpus, `--worktree` says which tree
/// that corpus is anchored to. Absent the second, the anchor is the corpus's
/// own directory, which is what every corpus written before this flag existed
/// resolves to and why no existing invocation moves.
pub fn resolve(
    repo_flag: Option<&str>,
    worktree_flag: Option<&str>,
    cwd: &Path,
    notes: &mut Vec<String>,
) -> Result<Repo> {
    let repo = match repo_flag {
        Some(p) => at(Path::new(p))?,
        // **Four cases and this is the order** (ADR-96174f1ac2b7): the flag,
        // which short-circuits everything as it always did; a declaration
        // matching this repository's identity, which wins over the tree and
        // says so; the walk, unchanged; and the refusal that already existed.
        None => match declared(cwd, notes)? {
            Some(repo) => repo,
            None => discover(cwd)?,
        },
    };
    match worktree_flag {
        None => Ok(repo),
        Some(p) => Ok(repo.anchored(anchor(Path::new(p))?)),
    }
}

/// Whether `corpus` is what this reader declared for the repository `cwd` sits
/// in (ADR-96174f1ac2b7).
///
/// **Asked of the map and never remembered from the resolution**, because the
/// caller that needs it is not the caller that resolved: `warn_if_outside_
/// repository` runs after `startup` and holds a `Repo`, which carries where the
/// corpus is and not how it was found. Reading the file again costs a file that
/// is not there for every reader who has declared nothing, and one that is for
/// the rest.
///
/// Silent on every error. A map that cannot be read is a map that declares
/// nothing here, and a warning is not the place to report it: the resolution
/// above already refuses on a file it cannot parse, so by the time anything
/// asks this, the file has been read once and answered.
pub fn is_declared(corpus: &Path, cwd: &Path) -> bool {
    let Ok(map) = crate::config::declarations() else {
        return false;
    };
    if map.is_empty() {
        return false;
    }
    let Some(id) = identity(cwd) else {
        return false;
    };
    map.get(&id)
        .is_some_and(|declared| same_corpus(Path::new(declared), corpus))
}

/// The corpus this reader has declared for the repository `cwd` sits in, if
/// there is one (ADR-96174f1ac2b7).
///
/// **Nothing is asked of git until a declaration exists to match.** An empty
/// map is the answer for every reader who has declared nothing, and it costs a
/// file that is not there. Only past that does this ask for the identity, which
/// is a git process — and its absence is not a refusal: a directory that is no
/// repository has no identity, matches no declaration, and falls through to the
/// walk. That is what keeps ADR-9307e5d214a7 true here, where a startup that
/// required git would turn away every verb that does not need it.
///
/// **A declaration that names no corpus is a refusal, never a fallback.**
/// Falling back to the walk would make a typo in the map indistinguishable from
/// having no map at all, which is the failure the whole design is arranged
/// against.
fn declared(cwd: &Path, notes: &mut Vec<String>) -> Result<Option<Repo>> {
    let map = crate::config::declarations()?;
    if map.is_empty() {
        return Ok(None);
    }
    let Some(id) = identity(cwd) else {
        return Ok(None);
    };
    let Some(declared) = map.get(&id) else {
        return Ok(None);
    };
    let root = Path::new(declared);
    let repo = at(root).map_err(|_| {
        CliError::new(
            ExitCode::Generic,
            format!("the corpus declared for {id} is not at {declared}"),
        )
        .with_hint(format!(
            "ank init --at {declared}, or correct the entry in {}",
            crate::config::corpora_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| crate::config::CORPORA_FILE.to_string())
        ))
    })?;

    // **Both roots named, and no verb fails.** A corpus in the tree under a
    // declaration is a reader who has one of each, and which one answered is
    // the single fact they need. It goes to standard error because stdout is a
    // parser's input (§4), and `--quiet` silences it like every other note.
    if let Ok(in_tree) = discover(cwd) {
        notes.push(format!(
            "corpus declared at {declared}, and {} also carries one: the \
             declaration answers",
            in_tree.corpus.display()
        ));
    }
    // Anchored to the tree the caller is standing in, which is what the corpus
    // is a corpus *of* (ADR-9e56318631f3). `--worktree` still overrides it, on
    // the same terms it overrides the nominal layout.
    Ok(Some(repo.anchored(worktree_of(cwd))))
}

/// The top of the work tree `cwd` sits in, or `cwd` itself where git cannot
/// say.
///
/// A scope glob is confronted from the root of the tree and not from wherever
/// the agent happened to run, so resolving it to `cwd` would make `src/**` mean
/// something different in every subdirectory.
fn worktree_of(cwd: &Path) -> PathBuf {
    // Through `git::toplevel` and not a `rev-parse` of its own, so that the
    // question is asked once however many callers want it
    // (TASK-5690eae1e008): the verb that resolved a corpus here is the same one
    // that will pass `ensure_usable` a moment later.
    crate::git::toplevel(cwd)
        .ok()
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| cwd.to_path_buf())
}

/// The work tree `--worktree` names, checked for the one property resolution
/// itself needs: that it is a directory.
///
/// **Git is not asked here**, and that is ADR-9307e5d214a7 rather than an
/// oversight: git is required per verb and never at startup, so `show`, `find`
/// and `graph` anchored to a directory that is no repository answer exactly
/// what they always answered. The verb that needs git in the work tree refuses
/// there, naming the work tree, which is the difference between a refusal a
/// caller can act on and a startup that turns away every verb over a
/// requirement most of them do not have.
fn anchor(path: &Path) -> Result<PathBuf> {
    if path.is_dir() {
        return Ok(path.to_path_buf());
    }
    Err(CliError::new(
        ExitCode::Generic,
        format!("--worktree {} is not a directory", path.display()),
    )
    .with_hint("--worktree names the tree the corpus is anchored to, not its corpus"))
}

// ---------------------------------------------------------------------------
// Peer corpora (§7, ADR-a1de673043b4)
// ---------------------------------------------------------------------------
//
// **A peer is declared, never discovered.** Nothing below walks the filesystem
// looking for a sibling `.ank/` and nothing reads a git remote: a peer is a key
// in `config.yml` and only that. Inference is how a corpus starts depending on
// where somebody happened to check something out, which is the absolute scope
// wearing a different hat.
//
// **Reading crosses, writing never does.** Everything here opens a `Store`,
// which reads files and creates none — deliberately not an `Index`, whose first
// act is to write `index.db` into the corpus it was pointed at. That single
// choice is what makes the title of TASK-13e802e46050 true, and the integration
// test asserts it from outside by comparing the peer's bytes before and after.
//
// **Claims do not cross**, and nothing here reads or writes `refs/ank/*` of a
// peer: that is the one lock ADR-a1de673043b4 left standing.

/// Whether `s` can be the name of a peer: the grammar lives in `ank-core`,
/// where a stored `blocked_by` entry is parsed against it too.
pub use ank_core::is_peer_name;

/// A scope entry that names a peer and a glob under that peer's root, as
/// `<peer>:<glob>` — the form §7 describes, and the only thing that crosses.
///
/// `None` for an ordinary local glob, which is every entry in every corpus that
/// federates with nobody. Callers that match a scope against the checkout's own
/// files use this to leave a cross-corpus entry alone: it names no file here and
/// never will, so treating it as a dead scope would make declaring a peer a
/// corpus fault.
pub fn peer_ref(entry: &str) -> Option<(&str, &str)> {
    let (name, glob) = entry.split_once(':')?;
    (is_peer_name(name) && !glob.is_empty()).then_some((name, glob))
}

/// A declared peer, opened for reading.
pub struct Peer {
    /// The name the declaration gave it, which is the name a scope entry spells.
    pub name: String,
    pub repo: Repo,
    /// The peer's own configuration — needed because a scope entry written
    /// *there* is resolved through the declarations *there* (§7).
    pub config: Config,
    /// The commit of the peer's default branch the corpus was read at
    /// (ADR-09b985a5627e): what a claim records as the state of the peer it
    /// was taken against (ADR-50952ba5e226).
    pub commit: String,
    /// The default branch that commit was read from, as the peer names it.
    pub branch: String,
    /// The path as the reader spells it, the override or the declaration: what
    /// a hint names in `ank --repo <path>`, resolved against the declaring root.
    pub declared: String,
}

/// The peer's root, as the declaration names it. A relative path is resolved
/// against the declaring repository's main checkout, which is the form worth
/// reviewing: an absolute one is a fact about one machine, and is used as
/// written.
fn declared_root(from: &Repo, declared: &str) -> PathBuf {
    let p = Path::new(declared);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        main_checkout(&from.corpus).join(p)
    }
}

/// Where `corpus` sits in the repository's **main** worktree: `corpus` itself
/// in the main checkout, and the same place under the main checkout's root, the
/// parent of the git common directory, in a linked worktree
/// (ADR-a14dabe4b259).
///
/// A linked worktree shares its repository's refs, its identity and therefore
/// its layout; only its path differs, and that path is wherever an orchestrator
/// happened to create it. Resolving `../api` from it made the answer depend on
/// that, and a worktree nested at `web/.worktrees/t2` lost every peer.
///
/// **No git process in the main checkout.** A `.git` directory at the corpus is
/// the main checkout, whose root is the anchor already, so the common case asks
/// the filesystem once and nothing else; a linked worktree has a `.git` file.
/// Only then is git asked, through the memoised [`crate::git::common_dir`] and
/// [`crate::git::toplevel`], one process for both. A corpus nested below its
/// toplevel keeps its place relative to it. Outside a repository, or where the
/// common directory is the worktree's own (a `--separate-git-dir` checkout), the
/// corpus is its own anchor, which is what it always was.
fn main_checkout(corpus: &Path) -> PathBuf {
    if corpus.join(".git").is_dir() {
        return corpus.to_path_buf();
    }
    let (Some(common), Some(git)) = (crate::git::common_dir(corpus), crate::git::git_dir(corpus))
    else {
        return corpus.to_path_buf();
    };
    if common == git {
        return corpus.to_path_buf();
    }
    let (Some(main), Ok(top)) = (common.parent(), crate::git::toplevel(corpus)) else {
        return corpus.to_path_buf();
    };
    let within = std::fs::canonicalize(corpus)
        .ok()
        .and_then(|c| {
            let top = std::fs::canonicalize(&top).ok()?;
            c.strip_prefix(&top).ok().map(Path::to_path_buf)
        })
        .unwrap_or_default();
    main.join(within)
}

/// Where the peer `name` of the corpus `from` is on this machine, and how to
/// spell it in a warning: the reader's override when there is one
/// (ADR-da2819aef598), the declaration in `config.yml` otherwise.
///
/// **The one resolution both ends of a binding go through.** A reader opens a
/// peer through its own declaration, and the peer's `bb:**` is resolved through
/// the peer's declaration back to the reader (`Peer::binds`); an override read
/// at only one of the two leaves the other comparing against a path that does
/// not exist here, and the binding still vanishes.
///
/// **An identity is asked only of a reader who has overridden something**, so a
/// reader who has not pays no git process for a feature they do not use. A
/// relative override resolves against the declaring root, as the declaration it
/// replaces does.
fn peer_root(from: &Repo, name: &str, declared: &str) -> Option<(PathBuf, String)> {
    if crate::config::has_peer_overrides() {
        if let Some(path) = identity(&from.corpus)
            .and_then(|id| crate::config::peer_override(&id, name))
            .filter(|p| !p.is_empty())
        {
            return Some((declared_root(from, &path), path));
        }
    }
    (!declared.is_empty()).then(|| (declared_root(from, declared), declared.to_string()))
}

/// The command that points the peer `name` of `from` somewhere else for this
/// reader alone, or the one that removes the declaration where the corpus has
/// no identity to key an override on.
fn settle(from: &Repo, name: &str) -> String {
    match identity(&from.corpus) {
        Some(id) => format!("ank config --user peers.{id}.{name} <path>"),
        None => format!("ank config --unset peers.{name}"),
    }
}

/// Whether two paths name the same corpus, asked of the filesystem rather than
/// of the strings.
///
/// `../front` from one root and an absolute path from another are the same
/// directory and must compare equal, which no textual comparison delivers —
/// symlinks, `..` and the case rules of Windows all sit in between. A path that
/// cannot be canonicalised does not exist, and two things that do not exist are
/// not the same corpus.
pub fn same_corpus(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The identity a reader keys a corpus on, or `None` for a tree with no history
/// (ADR-621a7fd96ce1).
///
/// **The root commit, and never the path.** [`same_corpus`] above answers the
/// same question by canonicalising two paths, and that is the right answer to
/// the question it is asked — is this the same directory — but it is the wrong
/// answer to the one a reader has: is this the same *corpus*. Two worktrees of
/// one repository share a corpus and have different paths; two clones of
/// different repositories can sit at the same path on two machines. A path is
/// neither stable nor unique, and it is the only thing a reader had.
///
/// The root commit is stable, cheap to read, and already the identity git itself
/// would use. It survives a move, a clone, a symlink and a rename, because none
/// of those writes history.
///
/// **The oldest root of `HEAD`**, asked with `--reverse` so the answer is the
/// first line rather than the last. A history can have several roots — a graft,
/// an unrelated branch merged in — and "the root commit" then names more than one
/// thing; taking the oldest is deterministic and it is the commit the repository
/// actually began at. Asked against `HEAD` rather than `--all` so that fetching
/// somebody's unrelated branch cannot change what this corpus is called.
///
/// **A tree with no commits has no identity, and says so** rather than falling
/// back to its path. That is the whole point: a value derived from the path would
/// be a value that changes when the directory moves, which is the defect this
/// exists to remove, reintroduced for the one case that cannot be answered. A
/// reader that needs to key such a corpus keys it on nothing and knows it.
///
/// **The walk is paid once per clone, never once per invocation**
/// (TASK-5690eae1e008). `rev-list --max-parents=0` has to traverse the entire
/// history to know it has found every root: measured on this repository at 1211
/// commits, 43ms warm against 5ms for a git process that reads nothing, and it
/// grows with the history where every other question a reader asks does not. So
/// the answer is remembered — for the process in [`IDENTITIES`], and for the
/// clone in the git directory, which is where per-worktree state belongs
/// ([`crate::git::git_dir`]) and where a caller can delete it.
///
/// **What is remembered is the root of `HEAD` in this worktree**, which is why
/// the file is the worktree's and not the repository's: a linked worktree
/// checked out on an orphan branch has a root of its own, and a cache shared
/// through `refs/` would let it answer for its neighbour.
///
/// A history rewritten down to its root is the one event that moves this, and
/// it moves the identity itself: the corpus is keyed on a commit that no longer
/// exists either way, and `rm <git-dir>/ank/identity` is what re-reads it. The
/// cache is written best effort — a read-only git directory costs the walk
/// again and nothing else.
pub fn identity(root: &Path) -> Option<String> {
    let memo = IDENTITIES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(seen) = memo.lock() {
        if let Some(hit) = seen.get(root) {
            return hit.clone();
        }
    }
    // The git directory before the walk, because where it answers the walk may
    // not have to happen at all. Outside a repository it answers `None` and the
    // walk below fails in its turn, which is the same answer arrived at the
    // same way.
    let kept = crate::git::git_dir(root).map(|d| d.join(KEPT_IDENTITY));
    let found = match kept.as_deref().and_then(remembered_identity) {
        Some(id) => Some(id),
        // Walked, and then written down — here and not above, so that a run
        // reading the file back does not rewrite it for nothing.
        None => {
            let walked = walk_to_root(root);
            if let (Some(path), Some(id)) = (kept.as_deref(), walked.as_ref()) {
                let _ = std::fs::create_dir_all(path.parent().expect("the file has a directory"));
                let _ = std::fs::write(path, format!("{id}\n"));
            }
            walked
        }
    };
    if let Ok(mut seen) = memo.lock() {
        seen.insert(root.to_path_buf(), found.clone());
    }
    found
}

/// Where the walk's answer is kept, under the worktree's git directory.
///
/// Undotted, like every directory git keeps its own state in: `.git/.ank` would
/// read as a corpus, and this is a cache — deleting it costs one walk.
const KEPT_IDENTITY: &str = "ank/identity";

/// Memo for [`identity`], keyed on the directory asked about. The answer is
/// remembered whether or not there was one: a tree with no history has no
/// identity, and asking again cannot produce one inside a process that has not
/// committed.
type Identities = OnceLock<Mutex<HashMap<PathBuf, Option<String>>>>;
static IDENTITIES: Identities = OnceLock::new();

/// The identity a previous invocation left in the git directory, or `None` when
/// there is none to read.
///
/// **Read as an object name or not at all.** A file holding anything but an
/// object name is a file somebody or something else wrote, and taking it would
/// key a corpus on a string that names no commit — the failure that would be
/// hardest to see, because everything downstream would agree with it. Forty hex
/// characters, or sixty-four where the repository hashes with SHA-256.
fn remembered_identity(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let id = text.trim().to_string();
    let named = matches!(id.len(), 40 | 64) && id.chars().all(|c| c.is_ascii_hexdigit());
    named.then_some(id)
}

/// The oldest root of `HEAD`, read from the history itself.
fn walk_to_root(root: &Path) -> Option<String> {
    let out = crate::git::run(root, &["rev-list", "--max-parents=0", "--reverse", "HEAD"]).ok()?;
    out.lines()
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Why a declared peer could not be opened: what to say about it, and the
/// command that settles it. One answer for the reader that degrades
/// ([`peers_of`]) and the one that refuses ([`open_peer`]), so the two can never
/// name different cures for the same peer.
struct Unopened {
    what: String,
    settle: String,
}

/// Opens the peer `name` that `from` declares as `declared`, for reading.
///
/// **At its default branch, never at its working tree** (ADR-09b985a5627e).
/// The peer's checkout is another agent's workspace: the branch it is on and
/// what it has not committed are that agent's business. So the corpus is read
/// out of git objects at the tip of the default branch, the local branch first
/// and `refs/remotes/origin/<branch>` second, and `repo.ank` points at that
/// reading while `repo.corpus` stays the peer's root, which is what its own
/// declarations and its refs resolve against.
///
/// **Which branch is the default** is the one thing asked of the checkout:
/// `default_branch` in its `config.yml`, then `refs/remotes/origin/HEAD`, the
/// order [`crate::git::resolve_default_branch`] gives everywhere else. The
/// configuration served is the one on that branch.
///
/// A peer with neither ref is unreadable, and degrades as an absent one does:
/// one warning naming it, and the local answer.
fn open(from: &Repo, name: &str, declared: &str) -> std::result::Result<Peer, Unopened> {
    let Some((root, declared)) = peer_root(from, name, declared) else {
        return Err(Unopened {
            what: format!("peer '{name}' declares no path"),
            settle: format!("ank config peers.{name} <path>"),
        });
    };
    // The layout differs here, which is the reader's to say and never
    // `config.yml`'s (ADR-da2819aef598).
    let repo = at(&root).map_err(|_| Unopened {
        what: format!("peer '{name}' at {declared} is not a corpus"),
        settle: settle(from, name),
    })?;
    let unreadable = || Unopened {
        what: format!("peer '{name}' at {declared} could not be read"),
        settle: format!("ank --repo {declared} config schema"),
    };
    let checkout = crate::config::load(&repo.config_path()).map_err(|_| unreadable())?;
    let branch = match checkout.default_branch.as_deref().map(str::trim) {
        Some(b) if !b.is_empty() => Some(b.to_string()),
        _ => crate::git::origin_head(&repo.corpus).ok().flatten(),
    };
    let Some(branch) = branch else {
        return Err(Unopened {
            what: format!("peer '{name}' at {declared} has no default branch to read"),
            settle: format!("ank --repo {declared} config default_branch <name>"),
        });
    };
    let Some((commit, _)) = crate::git::default_tip(&repo.corpus, &branch)
        .ok()
        .flatten()
    else {
        return Err(Unopened {
            what: format!(
                "peer '{name}' at {declared} has neither {branch} nor origin/{branch} to read"
            ),
            settle: format!("git -C {declared} fetch origin {branch}"),
        });
    };
    let Some(ank) = read_at(from, name, &repo, &commit) else {
        return Err(Unopened {
            what: format!("peer '{name}' at {declared} carries no corpus on {branch}"),
            settle: format!("ank --repo {declared} check"),
        });
    };
    let repo = Repo { ank, ..repo };
    let config = crate::config::load(&repo.config_path()).map_err(|_| unreadable())?;
    Ok(Peer {
        name: name.to_string(),
        repo,
        config,
        commit,
        branch,
        declared,
    })
}

/// Where the reading of a peer's corpus at `commit` is kept: under the
/// reader's git directory, where per-worktree state belongs and never under
/// the peer, which a reader does not write to (ADR-a1de673043b4). Outside a
/// repository, the temporary directory.
fn readings(from: &Repo, name: &str) -> PathBuf {
    crate::git::git_dir(&from.corpus)
        .map(|d| d.join("ank/peers"))
        .unwrap_or_else(|| std::env::temp_dir().join("ank-peers"))
        .join(name)
}

/// The peer's `.ank/` as its commit `commit` holds it, written out once and
/// kept: `None` when the commit carries no corpus where the checkout has one.
///
/// **Keyed by the commit**, which names its content: a reading that exists is
/// right by construction, and a verb run against a peer that has not moved
/// starts no `cat-file` at all. A missing one is read in **one** process
/// ([`crate::git::files_at`]), written beside its final place and renamed
/// into it, so a reader never meets half a corpus; two readers racing write
/// two copies, and the loser keeps the winner's.
///
/// The `Store` and the in-memory index then read it as they read any corpus,
/// which is why nothing downstream of [`open`] had to learn about git objects.
/// Readings of other commits are swept once they are ten minutes old, so a
/// verb still reading one when the peer moves is not pulled from under.
fn read_at(from: &Repo, name: &str, repo: &Repo, commit: &str) -> Option<PathBuf> {
    let dir = readings(from, name);
    let reading = dir.join(commit);
    if reading.is_dir() {
        return Some(reading);
    }
    let within = format!("./{ANK_DIR}");
    let files = crate::git::files_at(&repo.corpus, commit, &within).ok()??;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let partial = dir.join(format!(".partial-{}-{nanos}", std::process::id()));
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&partial)?;
        for (path, bytes) in &files {
            let target = partial.join(path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(target, bytes)?;
        }
        Ok(())
    })();
    if written.is_err() || std::fs::rename(&partial, &reading).is_err() {
        let _ = std::fs::remove_dir_all(&partial);
        if !reading.is_dir() {
            return None;
        }
    }
    sweep(&dir, commit);
    Some(reading)
}

/// Removes the readings of `dir` other than `kept` that nobody touched in the
/// last ten minutes, partial ones included.
fn sweep(dir: &Path, kept: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let old = std::time::Duration::from_secs(600);
    for entry in entries.flatten() {
        if entry.file_name().to_str() == Some(kept) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > old);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Every peer this repository declares, with one warning per peer that could
/// not be opened.
///
/// **Degrade, never fail** (§2). A peer absent from disk, or a corpus this build
/// cannot read, costs one line and the local answer — the rule `status --remote`
/// already follows for an unreachable remote, and the same reason: a reader does
/// not fail because something it was told about is missing. Each warning names
/// the peer and ends with the command that settles it.
pub fn peers_of(from: &Repo, cfg: &Config) -> (Vec<Peer>, Vec<String>) {
    let mut peers = Vec::new();
    let mut warnings = Vec::new();
    for (name, declared) in &cfg.peers {
        match open(from, name, declared) {
            Ok(peer) => peers.push(peer),
            Err(u) => warnings.push(format!("{}, answered without it ({})", u.what, u.settle)),
        }
    }
    (peers, warnings)
}

// ---------------------------------------------------------------------------
// An entity of a peer, named as `<id>@<peer>` (ADR-c23bef1cc93e)
// ---------------------------------------------------------------------------
//
// **The form the reader already prints.** `context` inside a peer names a
// constraint whose home is elsewhere as `ADR-…@aa`; this is the same form read
// back in. An identifier and a path keep different separators: `<peer>:<glob>`
// is a scope, `<id>@<peer>` is an entity, and the one spelt in the place of the
// other is refused naming the right one.
//
// **One place for every verb that reads an identifier**, `show`, `find` and
// `log` first and `blocked_by` next (TASK-08615a199a6a): parsing here, opening
// here, refusing here, so a verb cannot spell the form or its refusals its own
// way.

/// Whether `s` has the shape of an entity identifier or a prefix of one: a
/// kind, a dash, hex. Asked before an `@` or a `:` is read as naming a peer, so
/// that a log message such as `ask me@home` stays a message.
fn looks_like_id(s: &str) -> bool {
    let Some((kind, hex)) = s.split_once('-') else {
        return false;
    };
    !kind.is_empty()
        && kind.chars().all(|c| c.is_ascii_alphabetic())
        && !hex.is_empty()
        && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// An identifier naming an entity of a peer, as `<id>@<peer>`: the id (or a
/// prefix of one) and the peer's name. `None` for anything else, a local id
/// included.
pub fn peer_id(raw: &str) -> Option<(&str, &str)> {
    let (id, name) = raw.rsplit_once('@')?;
    (looks_like_id(id) && is_peer_name(name)).then_some((id, name))
}

/// An identifier spelt in the scope form, `<peer>:<id>`: the id and the peer,
/// so the refusal can name `<id>@<peer>`.
fn scope_spelt_id(raw: &str) -> Option<(&str, &str)> {
    peer_ref(raw)
        .filter(|(_, id)| looks_like_id(id))
        .map(|(name, id)| (id, name))
}

/// Opens the peer `name` that `from` declares, or refuses naming the command
/// that settles it.
///
/// **Refuse, never degrade** — the opposite of [`peers_of`], deliberately. A
/// listing that cannot read a peer has a smaller answer to give; a verb asked
/// for one entity of that peer has none, and answering from the local corpus
/// would answer a different question.
pub fn open_peer(from: &Repo, cfg: &Config, name: &str) -> Result<Peer> {
    let Some(declared) = cfg.peers.get(name) else {
        return Err(CliError::new(
            ExitCode::NotFound,
            format!("no peer '{name}' is declared in this corpus"),
        )
        .with_hint(format!("ank config peers.{name} <path>")));
    };
    open(from, name, declared).map_err(|u| {
        CliError::new(
            ExitCode::Environment,
            format!("{}, nothing to read", u.what),
        )
        .with_hint(u.settle)
    })
}

/// Where an identifier a verb was handed lives.
pub enum Reach<'a> {
    /// In this corpus, as given.
    Here(&'a str),
    /// In a declared peer, opened for reading: the peer, and the id there.
    Peer(Box<Peer>, &'a str),
}

/// Resolves the corpus an identifier handed to `verb` names.
///
/// `<id>@<peer>` opens the peer, or refuses when it is not declared or cannot
/// be read. `<peer>:<id>`, the scope form, is refused naming
/// `ank <verb> <id>@<peer>`. `<hex>@<peer>`, a declared peer's id without its
/// kind, is refused naming the form that works. Anything else is local, as it
/// always was.
pub fn reach<'a>(from: &Repo, cfg: &Config, verb: &str, raw: &'a str) -> Result<Reach<'a>> {
    kindless(from, cfg, verb, raw)?;
    reach_or_message(from, cfg, verb, raw)
}

/// [`reach`] for a verb whose argument may also be a message, `log`: a
/// kindless `<hex>@<peer>` is not refused there but left local, so that the
/// verb never has to guess which of the two it was handed.
pub fn reach_or_message<'a>(
    from: &Repo,
    cfg: &Config,
    verb: &str,
    raw: &'a str,
) -> Result<Reach<'a>> {
    if let Some((id, name)) = peer_id(raw) {
        return Ok(Reach::Peer(Box::new(open_peer(from, cfg, name)?), id));
    }
    if let Some((id, name)) = scope_spelt_id(raw) {
        return Err(CliError::new(
            ExitCode::NotFound,
            format!("{raw} is a scope's form: an entity of peer '{name}' is named {id}@{name}"),
        )
        .with_hint(format!("ank {verb} {id}@{name}")));
    }
    Ok(Reach::Here(raw))
}

/// Refuses `<hex>@<peer>`, a declared peer's identifier given without its
/// kind (TASK-70c5bfe56e15).
///
/// **The kind stays mandatory**: it is what tells an identifier from a message
/// such as `ask me@home`. What a near miss gets is the form that works rather
/// than "not found": the peer's entities whose hex starts with the prefix are
/// named with their kind, and when none does the refusal states the form.
fn kindless(from: &Repo, cfg: &Config, verb: &str, raw: &str) -> Result<()> {
    let Some((hex, name)) = raw.rsplit_once('@') else {
        return Ok(());
    };
    if hex.is_empty()
        || !hex.chars().all(|c| c.is_ascii_hexdigit())
        || !cfg.peers.contains_key(name)
    {
        return Ok(());
    }
    let peer = open_peer(from, cfg, name)?;
    let store = Store::new(&peer.repo.ank);
    let mut ids = store.list_ids()?;
    ids.extend(store.archived_ids()?);
    let lower = hex.to_ascii_lowercase();
    let mut kinds: Vec<&str> = ids
        .iter()
        .filter(|id| id.hex().starts_with(&lower))
        .map(|id| id.kind().prefix())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    let forms: Vec<String> = kinds.iter().map(|k| format!("{k}{hex}@{name}")).collect();
    Err(match forms.first() {
        Some(first) => CliError::new(
            ExitCode::NotFound,
            format!(
                "{raw} has no kind: a peer id carries one, and peer '{name}' holds {}",
                forms.join(", ")
            ),
        )
        .with_hint(format!("ank {verb} {first}")),
        None => CliError::new(
            ExitCode::NotFound,
            format!(
                "{raw} has no kind: a peer id carries one, as <KIND>-<hex>@{name}, \
                 and peer '{name}' holds nothing starting with {hex}"
            ),
        )
        .with_hint(format!("ank find @{name}")),
    })
}

/// A `blocked_by` entry as it was typed: a local identifier, or `<id>@<peer>`
/// resolved in that peer (ADR-c23bef1cc93e).
pub enum Blocker {
    Here(EntityId),
    Peer(ank_core::PeerBlocker),
}

/// Resolves a blocker typed to `new` or `amend`, `verb` naming the command a
/// refusal of the scope form points to.
///
/// **Resolved at creation**, in the peer as a local one is here: an edge naming
/// a task the peer does not hold would otherwise surface much later, in
/// `check`, as a fault nobody can attribute. The peer is read and never
/// written: [`Store::resolve`] lists its files and opens no index.
///
/// **A task found only on another local branch of the peer** is accepted, and
/// `warnings` gets one line naming the branch (ADR-09b985a5627e): the pair is
/// planned before either lands, and the edge holds until the task is done on
/// the peer's default branch. A task no branch holds keeps the refusal, which
/// is what catches a mistyped id.
pub fn blocker(
    from: &Repo,
    cfg: &Config,
    verb: &str,
    raw: &str,
    warnings: &mut Vec<String>,
) -> Result<Blocker> {
    match reach(from, cfg, verb, raw.trim())? {
        Reach::Here(prefix) => Ok(Blocker::Here(Store::new(&from.ank).resolve(prefix)?)),
        Reach::Peer(peer, prefix) => {
            let id = match Store::new(&peer.repo.ank).resolve(prefix) {
                Ok(id) => id,
                Err(e @ crate::store::StoreError::NotFound(_)) => {
                    let Some((branch, id)) = peer.branch_holding(prefix) else {
                        return Err(peer.refusal(e));
                    };
                    warnings.push(format!(
                        "{id}@{} is held by peer '{}' only on its branch '{branch}', \
                         not on {}: the edge holds until it is done there",
                        peer.name, peer.name, peer.branch
                    ));
                    id
                }
                Err(e) => return Err(peer.refusal(e)),
            };
            Ok(Blocker::Peer(ank_core::PeerBlocker {
                id,
                peer: peer.name.clone(),
            }))
        }
    }
}

impl Peer {
    /// The first local branch of this peer other than its default one whose
    /// corpus holds a task `prefix` resolves to, with that task's id.
    ///
    /// **The rare path, paid only on a miss at the default branch**: one
    /// `for-each-ref` over `refs/heads/`, then one tree read per branch
    /// ([`crate::git::trees_at`]), and nothing is written out. `None` when no branch holds it, or when git
    /// cannot answer.
    pub fn branch_holding(&self, prefix: &str) -> Option<(String, EntityId)> {
        let cwd = &self.repo.corpus;
        let heads = crate::git::run(
            cwd,
            &[
                "for-each-ref",
                "--format=%(objectname) %(refname:short)",
                "refs/heads/",
            ],
        )
        .ok()?;
        let within = format!("./{ANK_DIR}/{}", Store::ENTITIES_DIR);
        for (object, name) in heads.lines().filter_map(|l| l.split_once(' ')) {
            if name == self.branch {
                continue;
            }
            let Ok(mut listed) = crate::git::trees_at(cwd, object, std::slice::from_ref(&within))
            else {
                continue;
            };
            let ids: Vec<EntityId> = listed
                .pop()
                .flatten()
                .unwrap_or_default()
                .iter()
                .filter(|e| e.is_blob())
                .filter_map(|e| EntityId::parse(e.name.strip_suffix(".md")?).ok())
                .filter(|id| id.kind() == ank_core::EntityKind::Task)
                .collect();
            if let Ok(id) = ank_core::resolve_prefix(prefix, ids.iter()) {
                return Some((name.to_string(), id.clone()));
            }
        }
        None
    }
}

impl Peer {
    /// The status of every task this peer holds, archived ones included, as
    /// its corpus holds them on disk: the read `context` already makes, and no
    /// fetch (ADR-c23bef1cc93e). Built in memory, since opening the index on
    /// disk writes `index.db` into the peer (ADR-a1de673043b4).
    pub fn statuses(&self) -> Result<HashMap<EntityId, String>> {
        Ok(crate::index::Index::in_memory_with_archive(&self.repo.ank)?
            .all()?
            .into_iter()
            .filter(|r| r.kind == ank_core::EntityKind::Task)
            .map(|r| (r.id, r.status))
            .collect())
    }

    /// A refusal of the store, read through this peer: the identifier it names
    /// and the command it hints carry `@<peer>`, or the reader would be sent to
    /// a local command about an entity it does not hold.
    ///
    /// **An identifier the peer does not hold** names the listing of what it
    /// does, `ank find @<peer>`: `ank find <id>@<peer>` would answer an empty
    /// page, a hint that fails the way its refusal did.
    pub fn refusal(&self, e: crate::store::StoreError) -> CliError {
        use crate::store::StoreError;
        let name = &self.name;
        match e {
            StoreError::NotFound(id) => CliError::new(
                ExitCode::NotFound,
                format!("entity not found in peer '{name}': {id}@{name}"),
            )
            .with_hint(format!("ank find @{name}")),
            StoreError::PrefixTooShort(p) => CliError::new(
                ExitCode::NotFound,
                format!("prefix too short '{p}@{name}' (minimum 4 characters)"),
            )
            .with_hint(format!("ank find @{name}")),
            StoreError::AmbiguousPrefix { prefix, candidates } => CliError::new(
                ExitCode::NotFound,
                format!(
                    "ambiguous prefix '{prefix}@{name}': {}",
                    candidates
                        .iter()
                        .map(|c| format!("{c}@{name}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .with_hint(
                candidates
                    .first()
                    .map(|c| format!("ank show {c}@{name}"))
                    .unwrap_or_else(|| format!("ank find @{name}")),
            ),
            other => other.into(),
        }
    }

    /// Whether a scope entry written in this peer's corpus binds `reader`.
    ///
    /// The name is resolved through **this peer's** declarations, never the
    /// reader's: that is what makes the entry mean the same thing wherever it is
    /// read, and mean nothing at all where the peer is not declared (§7).
    ///
    /// **Compared by identity, and never by path alone** (ADR-621a7fd96ce1,
    /// TASK-d1996aa9851d). The declaration names one directory, and every
    /// worktree of that repository is the same corpus at another path: compared
    /// by path, a linked worktree was dropped with no warning, and an override
    /// pointing at it only moved the hole to the main checkout. The path is
    /// still asked first, because it answers the common case with no git
    /// process; only a miss asks both identities, memoised per root, so the
    /// count does not grow with the entities read (ADR-cc65). The resolved
    /// root still has to be a corpus, and one naming a third repository has
    /// another root commit and binds nobody here.
    pub fn binds(&self, name: &str, reader: &Repo) -> bool {
        // Through the reader's override too, or a peer whose layout differs
        // here would be opened and then bind nothing (ADR-da2819aef598).
        let Some((root, _)) = self
            .config
            .peers
            .get(name)
            .and_then(|declared| peer_root(&self.repo, name, declared))
        else {
            return false;
        };
        if same_corpus(&root, &reader.corpus) {
            return true;
        }
        if !root.join(ANK_DIR).is_dir() {
            return false;
        }
        match (identity(&root), identity(&reader.corpus)) {
            (Some(theirs), Some(ours)) => theirs == ours,
            _ => false,
        }
    }
}

impl Peer {
    /// Whether this peer declares, under any name, a peer resolving back to
    /// `reader` (TASK-971e568f4d7f).
    ///
    /// A binding needs a declaration at both ends: the reader's to read this
    /// peer at all, and this peer's to resolve its `<name>:<glob>` entries back
    /// to the reader. The second is read from this peer's `config.yml` at its
    /// default branch, the one [`open`] served, through [`Peer::binds`], so a
    /// declaration naming a third repository or no corpus is not one.
    pub fn declares_back(&self, reader: &Repo) -> bool {
        self.config
            .peers
            .keys()
            .any(|name| self.binds(name, reader))
    }

    /// The command that completes the binding in this peer: a declaration of
    /// `reader` in this peer's `config.yml`, spelt as the path from the peer's
    /// main checkout to the reader's (ADR-a14dabe4b259), under the name of the
    /// reader's directory when that is a peer name.
    ///
    /// Only a command: the repair lives in another repository, and nothing is
    /// written there (ADR-a1de673043b4).
    pub fn back_declaration(&self, reader: &Repo) -> String {
        let ours = main_checkout(&reader.corpus);
        let theirs = main_checkout(&self.repo.corpus);
        let name = ours
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| ank_core::is_peer_name(n))
            .unwrap_or_else(|| "<name>".to_string());
        let path =
            relative(&theirs, &ours).unwrap_or_else(|| ours.to_string_lossy().replace('\\', "/"));
        format!("ank --repo {} config peers.{name} {path}", self.declared)
    }
}

/// `to` as a path relative to `from`, with forward slashes, or `None` where the
/// two share no root to walk from (two drives on Windows) or do not exist.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let from = std::fs::canonicalize(from).ok()?;
    let to = std::fs::canonicalize(to).ok()?;
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if shared == 0 {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); a.len() - shared];
    parts.extend(
        b[shared..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().to_string()),
    );
    Some(if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    })
}

// ---------------------------------------------------------------------------
// A corpus written by a newer binary
// ---------------------------------------------------------------------------

/// A corpus declaring an entity schema this build does not read
/// (TASK-ca7b61b00896).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaAhead {
    /// The newest schema any entity declares.
    pub found: u32,
    /// The newest this binary reads, which is `SCHEMA_VERSION`.
    pub supported: u32,
    /// How many entities declare a schema past `supported`. Counted, because
    /// it is what a reader compares against the listing that just came up
    /// short.
    pub entities: usize,
}

/// The entity schema a published release reads, as it stood when this build was
/// made, or `None` where the build had no tag to ask (TASK-7a2c9d1b13a0).
///
/// Stamped by the build script from the newest tag's own source, so nothing here
/// is remembered and nothing is guessed. `None` is *not known*, never *does not
/// exist*, and the wording below keeps that difference.
pub fn released_schema() -> Option<u32> {
    option_env!("ANK_RELEASED_SCHEMA")
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse().ok())
}

impl SchemaAhead {
    /// The two lines the caller prints, warning first, next step second.
    ///
    /// Built here rather than at the printing site so that the wording is
    /// asserted where the numbers are, and so that a second caller cannot
    /// phrase the same fact differently.
    ///
    /// **The next step has to resolve the state the first line describes**, and
    /// the one it used to name did not. Measured in use: a corpus at schema 4
    /// against a binary reading 3, and the install it named would have fetched
    /// the very build that had just refused — schema 4 had landed on the default
    /// branch after the tag, so no published version read that corpus at all,
    /// and the two copies even printed the same version string. §4 asks for the
    /// command to run next; naming one that returns the caller where they were
    /// is worse than naming none, because the remedy visibly does nothing and
    /// the reader concludes the tool is broken rather than that their copy is
    /// old (TASK-7a2c9d1b13a0).
    ///
    /// So there are two roads and the build knows which one it can name.
    /// `released` is what a published version reads, derived at build time from
    /// the newest tag: at or above what the corpus declares, reinstalling is the
    /// answer; anything else — including not knowing — and the answer is the
    /// tree or a wait, which is always true and never circular.
    ///
    /// What both keep is `ank --version`. Naming the build with its commit is
    /// what let two copies claiming the same version be told apart at all, and
    /// the count of entities left out is what makes the warning actionable
    /// rather than vague.
    pub fn lines(&self, released: Option<u32>) -> (String, String) {
        let entities = if self.entities == 1 {
            "1 entity".to_string()
        } else {
            format!("{} entities", self.entities)
        };
        let next = match released {
            Some(released) if released >= self.found => {
                "the binary is older than the corpus: ank --version names the build, \
                 npm install -g @haksolot/ank replaces it"
                    .to_string()
            }
            _ => format!(
                "no release is known to read schema {}: ank --version names the build, \
                 build from the tree or wait for a release",
                self.found
            ),
        };
        (
            format!(
                "corpus at schema {}, this binary reads {}: {entities} left out of every listing",
                self.found, self.supported
            ),
            next,
        )
    }
}

/// The schema an entity file declares, read from its frontmatter and nothing
/// else.
///
/// Deliberately not a parse: a file one schema ahead is precisely the file
/// `parse_entity` refuses, so asking it would answer the question with the
/// failure the question exists to explain. Reading stops at the closing `---`,
/// so a `schema:` in a body is never mistaken for the field, and only the head
/// of each file is ever touched.
pub fn declared_schema(path: &Path) -> Option<u32> {
    let lines = BufReader::new(std::fs::File::open(path).ok()?).lines();
    declared_schema_in_lines(lines.map(|l| l.ok()))
}

/// [`declared_schema`] of bytes already read, which is what the index refresh
/// holds for every file whose content it takes in (TASK-af4c904627be): one
/// rule for the field, whether the head is read for it or was read anyway.
pub fn declared_schema_in(text: &str) -> Option<u32> {
    declared_schema_in_lines(text.lines().map(|l| Some(l.to_string())))
}

fn declared_schema_in_lines(mut lines: impl Iterator<Item = Option<String>>) -> Option<u32> {
    // The frontmatter opens on the first line; anything else is not an entity
    // and has no schema to declare.
    if lines.next()??.trim_end() != "---" {
        return None;
    }
    for line in lines {
        let line = line?;
        let line = line.trim_end();
        if line == "---" {
            return None;
        }
        // At column zero, so that an indented `schema:` inside a block scalar
        // is not read as the field.
        if let Some(value) = line.strip_prefix("schema:") {
            return value.trim().parse().ok();
        }
    }
    None
}

impl SchemaAhead {
    /// What a set of declared schemas amounts to: `None` when none is past the
    /// one this build reads. One fold for the two places that know the
    /// schemas, the index and the walk below, so they cannot count apart.
    pub fn of(declared: impl IntoIterator<Item = u32>) -> Option<SchemaAhead> {
        let mut found = SCHEMA_VERSION;
        let mut entities = 0;
        for schema in declared {
            if schema > SCHEMA_VERSION {
                entities += 1;
                found = found.max(schema);
            }
        }
        (entities > 0).then_some(SchemaAhead {
            found,
            supported: SCHEMA_VERSION,
            entities,
        })
    }
}

/// Whether this corpus declares a schema this build does not know, by reading
/// the head of every hot entity file.
///
/// **No longer what a verb asks** (TASK-af4c904627be). It was asked at startup
/// of every verb, and the read of every hot file it costs was the whole of the
/// slope a read verb paid per hot file: 81% of `show <id>`'s read system calls
/// at 4,573 hot files (TASK-2e2a2d0f1f97). The index records the schema each
/// file declares when its refresh takes the file in, which it does for every
/// file whose bytes changed, a file it cannot parse included, so
/// [`crate::index::Index::schema_ahead`] answers instead. This walk is what
/// answers when no index can be opened at all.
pub fn schema_ahead(repo: &Repo) -> Option<SchemaAhead> {
    schema_ahead_walked(&repo.ank)
}

/// [`schema_ahead`] for the `.ank/` directory `ank`.
pub fn schema_ahead_walked(ank: &Path) -> Option<SchemaAhead> {
    let store = Store::new(ank);
    let ids = store.list_ids().ok()?;
    SchemaAhead::of(
        ids.iter()
            .filter_map(|id| declared_schema(&store.read_path_of(id))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Temp {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "ank-repo-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(p.join(ANK_DIR).join("tasks")).unwrap();
            Temp(p)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn walks_up_from_a_deep_subdirectory() {
        let t = Temp::new();
        let deep = t.0.join("crates").join("ank-cli").join("src");
        fs::create_dir_all(&deep).unwrap();

        let repo = discover(&deep).unwrap();
        assert_eq!(repo.corpus, t.0);
        assert_eq!(repo.ank, t.0.join(ANK_DIR));
    }

    #[test]
    fn a_missing_ank_dir_exits_pointing_at_ank_init() {
        let empty = std::env::temp_dir().join(format!("ank-empty-{}", std::process::id()));
        fs::create_dir_all(&empty).unwrap();
        // The walk up may reach a real Ank repository depending on where temp
        // lives; we only assert when resolution does fail.
        if let Err(err) = discover(&empty) {
            assert_eq!(err.code, ExitCode::Generic);
            assert_eq!(err.hint.as_deref(), Some("ank init"));
        }
        let _ = fs::remove_dir_all(&empty);
    }

    #[test]
    fn explicit_repo_accepts_the_root_and_the_ank_dir() {
        let t = Temp::new();
        assert_eq!(at(&t.0).unwrap().corpus, t.0);
        assert_eq!(at(&t.0.join(ANK_DIR)).unwrap().corpus, t.0);
    }

    #[test]
    fn the_repo_flag_short_circuits_the_walk_up() {
        let t = Temp::new();
        let elsewhere = std::env::temp_dir();
        let via_flag = resolve(
            Some(t.0.to_str().unwrap()),
            None,
            &elsewhere,
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(via_flag.corpus, t.0);
    }

    /// Writes an entity declaring `schema`, with `extra` appended to the body.
    fn seed(t: &Temp, id: &str, schema: u32, extra: &str) {
        let dir = t.0.join(ANK_DIR).join("entities");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{id}.md")),
            format!(
                "---\nid: {id}\ntype: task\nslug: example\ntitle: Example\n\
                 created: 2026-07-28T00:00:00Z\nstatus: open\nscope:\n  - src/**\n\
                 blocked_by: []\nschema: {schema}\nversion: 1\n---\n\nBody.\n{extra}"
            ),
        )
        .unwrap();
    }

    /// The one form that crosses, and the forms that must not be mistaken for
    /// it (§7).
    #[test]
    fn a_scope_entry_names_a_peer_only_in_the_form_the_spec_gives() {
        assert_eq!(peer_ref("front:src/**"), Some(("front", "src/**")));
        assert_eq!(
            peer_ref("ank-core:crates/**"),
            Some(("ank-core", "crates/**"))
        );

        // An ordinary local glob, which is every entry in every corpus that
        // federates with nobody.
        assert_eq!(peer_ref("src/**"), None);
        assert_eq!(peer_ref("docs/spec.md"), None);
        // A Windows drive letter. This is why a peer name is two characters at
        // minimum: one corpus must not mean two things depending on the machine
        // reading it.
        assert_eq!(peer_ref("C:/Windows/**"), None);
        // A name with nothing under it names no files.
        assert_eq!(peer_ref("front:"), None);
        // A name a declaration could never carry.
        assert_eq!(peer_ref("front end:src/**"), None);
    }

    /// A peer absent from disk is one warning and no peer, never a failure
    /// (§2). The reader answers, which is the whole of "degrade".
    #[test]
    fn an_absent_peer_is_one_warning_and_the_local_answer() {
        let t = Temp::new();
        let repo = Repo::at(t.0.clone());
        let cfg = crate::config::parse(
            "schema: 1\npeers:\n  gone: ../nowhere\n  blank: \"\"\n",
            Path::new("config.yml"),
        )
        .unwrap();

        let (peers, warnings) = peers_of(&repo, &cfg);
        assert!(peers.is_empty());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(
            warnings.iter().any(|w| w.contains("peer 'gone'")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("peer 'blank' declares no path")),
            "{warnings:?}"
        );
    }

    /// A declaration resolves relative to the root that wrote it, and `binds`
    /// answers about the corpus it actually names — not about the string.
    #[test]
    fn a_peer_declaration_resolves_against_the_root_that_wrote_it() {
        let a = Temp::new();
        let b = Temp::new();
        let to_b = format!("../{}", b.0.file_name().unwrap().to_string_lossy());
        let to_a = format!("../{}", a.0.file_name().unwrap().to_string_lossy());
        for (t, peer, path) in [(&a, "bee", &to_b), (&b, "ay", &to_a)] {
            fs::write(
                t.0.join(ANK_DIR).join("config.yml"),
                format!("schema: 1\ndefault_branch: main\npeers:\n  {peer}: {path}\n"),
            )
            .unwrap();
        }
        // B is read at its default branch (ADR-09b985a5627e), so it is committed.
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "-A"],
            &[
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "init",
            ],
        ] {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(&b.0)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }

        // A has a git directory, which is where its readings of B are kept.
        let out = std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&a.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");

        let ra = Repo::at(a.0.clone());
        let rb = Repo::at(b.0.clone());
        let cfg_a = crate::config::load(&ra.config_path()).unwrap();

        let (peers, warnings) = peers_of(&ra, &cfg_a);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(peers.len(), 1);
        let bee = &peers[0];
        assert_eq!(bee.name, "bee");
        assert!(same_corpus(&bee.repo.corpus, &b.0));

        // The name is resolved through the peer's own declarations, so `ay`
        // written in B points back at A -- and a name B does not declare points
        // nowhere at all.
        assert!(bee.binds("ay", &ra));
        assert!(!bee.binds("ay", &rb));
        assert!(!bee.binds("undeclared", &ra));
    }

    #[test]
    fn a_corpus_this_binary_reads_is_not_ahead() {
        let t = Temp::new();
        seed(&t, "TASK-000000000001", SCHEMA_VERSION, "");
        seed(&t, "TASK-000000000002", 1, "");
        assert_eq!(schema_ahead(&Repo::at(t.0.clone())), None);
    }

    #[test]
    fn the_newest_schema_ahead_is_named_and_the_entities_counted() {
        let t = Temp::new();
        seed(&t, "TASK-000000000001", SCHEMA_VERSION + 1, "");
        seed(&t, "TASK-000000000002", SCHEMA_VERSION + 3, "");
        // Readable, and therefore not counted: the number is what the listing
        // is short by, not the size of the corpus.
        seed(&t, "TASK-000000000003", 1, "");

        let ahead = schema_ahead(&Repo::at(t.0.clone())).expect("two entities are ahead");
        assert_eq!(ahead.found, SCHEMA_VERSION + 3);
        assert_eq!(ahead.supported, SCHEMA_VERSION);
        assert_eq!(ahead.entities, 2);
    }

    #[test]
    fn a_schema_line_in_a_body_is_not_the_field() {
        // The reason reading stops at the closing `---`. A body is free prose
        // and may quote anything, this line included.
        let t = Temp::new();
        seed(
            &t,
            "TASK-000000000001",
            1,
            &format!("\nschema: {}\n", SCHEMA_VERSION + 9),
        );
        assert_eq!(schema_ahead(&Repo::at(t.0.clone())), None);
    }

    /// One `SchemaAhead` for the wording tests: a corpus at 4 against a build
    /// that reads 3, which is the state measured in use.
    fn ahead() -> SchemaAhead {
        SchemaAhead {
            found: 4,
            supported: 3,
            entities: 1,
        }
    }

    #[test]
    fn the_message_counts_in_words_the_reader_can_check() {
        let one = ahead();
        let (what, next) = one.lines(None);
        assert!(
            what.contains("schema 4") && what.contains("reads 3"),
            "{what}"
        );
        assert!(what.contains("1 entity left"), "{what}");
        assert!(next.contains("ank --version"), "{next}");

        let many = SchemaAhead { entities: 2, ..one };
        assert!(
            many.lines(None).0.contains("2 entities left"),
            "{}",
            many.lines(None).0
        );
    }

    /// A release reads the corpus, so reinstalling is the answer and the message
    /// says so (TASK-7a2c9d1b13a0).
    #[test]
    fn a_release_that_reads_the_corpus_is_the_install_command() {
        let (_, next) = ahead().lines(Some(4));
        assert!(
            next.contains("npm install -g @haksolot/ank"),
            "the road that resolves it is named: {next}"
        );
        assert!(!next.contains("build from the tree"), "{next}");

        // Above the corpus is the same case: a release that reads 5 reads 4.
        let (_, next) = ahead().lines(Some(5));
        assert!(next.contains("npm install -g @haksolot/ank"), "{next}");
    }

    /// No release reads it, so the install is the one command that must not be
    /// named: it fetches the build that has just refused, and a reader who
    /// follows it concludes the tool is broken rather than that their copy is
    /// old.
    #[test]
    fn no_release_that_reads_the_corpus_names_the_tree_and_never_the_install() {
        for released in [None, Some(0), Some(3)] {
            let (_, next) = ahead().lines(released);
            assert!(
                !next.contains("npm install"),
                "{released:?} sent the reader to reinstall the build that refused: {next}"
            );
            assert!(
                next.contains("build from the tree or wait for a release"),
                "{released:?}: {next}"
            );
            assert!(
                next.contains("no release is known to read schema 4"),
                "{next}"
            );
            assert!(next.contains("ank --version"), "{next}");
        }
    }

    /// **Not known is not the same as does not exist**, and the wording carries
    /// the difference: a build with no tag to ask says what it knows and names
    /// the road that works either way.
    #[test]
    fn an_unknown_release_schema_claims_nothing_about_a_release() {
        let (_, next) = ahead().lines(None);
        assert!(next.contains("no release is known"), "{next}");
        assert!(!next.contains("no release exists"), "{next}");
    }
}
