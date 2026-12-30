//! The done verb: verification, proofs, and the completion ref (§4, §7).
//!
//! The point where "faking must cost more than doing" becomes code.
//!
//! **Two modes, never ambiguous.** A task that declares `verify` has all of its
//! verifiers run by Ank, and `--proof` is refused — the agent cannot
//! short-circuit its own verification. A task that declares none requires
//! `--proof`, and Ank validates what it can: a `commit:` is checked against
//! git, an `assertion:` is recorded as it stands and marked weak. The two modes
//! never overlap, so there is no combination in which an agent chooses how much
//! verification to submit to.
//!
//! **The frozen criterion is checked before anything runs.** The freeze is
//! anchored in the claim record, not defended by this command
//! (ADR-6b3f19e08a24): editing the file unblocks nothing, it only makes the
//! divergence visible, and it surfaces here as a code 6 before a single
//! verifier starts.
//!
//! **The ref is not deleted, it is transformed** (ADR-6d8736c04cfa). A `done`
//! lives on the branch that produced it, so between the work and the merge the
//! task would look free to every other agent. The claim record becomes a
//! completion record pointing at the commit, with no TTL, and only `check`
//! prunes it once the default branch has caught up.
//!
//! A `done` that fails leaves the ref exactly as it was. Transforming it before
//! the verdict is in would mark a task finished that is not, and nobody could
//! pick it up again.

use crate::claim::{self, ClaimRecord, Held, Record};
use crate::cli::{CliError, Invocation, Result};
use crate::config::Config;
use crate::git;
use crate::repo::Repo;
use crate::store::{version_of, Store};
use crate::verify;
use ank_contract::ExitCode;
use ank_core::{
    freeze_hash_short, verify_frozen, Entity, EntityId, Proof, ProofType, ProofVia, ScopeSet,
    TaskStatus,
};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;

fn parse_proof_type(text: &str) -> Option<ProofType> {
    match text {
        "commit" => Some(ProofType::Commit),
        "human-review" => Some(ProofType::HumanReview),
        "assertion" => Some(ProofType::Assertion),
        "test" => Some(ProofType::Test),
        _ => None,
    }
}

/// A hash of the scope files' content at execution time, `scope/<hash>`.
///
/// This is what actually captures what was tested. An agent's nominal case is
/// an uncommitted working tree, so anchoring on the HEAD sha alone would almost
/// always point at a state nobody ran anything against.
pub fn scope_hash(root: &Path, globs: &[String]) -> Option<String> {
    let set = ScopeSet::new(globs).ok()?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    collect(root, root, &set, &mut files, 0);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = Sha256::new();
    for (rel, bytes) in &files {
        h.update(rel.as_bytes());
        h.update([0]);
        h.update(bytes);
        h.update([0]);
    }
    Some(format!("scope/{}", &hex::encode(h.finalize())[..12]))
}

fn collect(
    root: &Path,
    dir: &Path,
    set: &ScopeSet,
    out: &mut Vec<(String, Vec<u8>)>,
    depth: usize,
) {
    // A guard rather than a promise of completeness: a scope pointing at a
    // pathologically deep tree should cost a truncated hash, not a stack.
    if depth > 32 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Neither is ever in a scope, and both are large.
        if name == ".git" || name == "target" {
            continue;
        }
        if path.is_dir() {
            collect(root, &path, set, out, depth + 1);
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if set.matches(&rel) {
            if let Ok(bytes) = std::fs::read(&path) {
                out.push((rel, bytes));
            }
        }
    }
}

pub fn run(
    inv: &Invocation,
    repo: &Repo,
    cfg: &Config,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let store = Store::new(&repo.ank);

    // Everything this verb anchors is in the code and not in the corpus
    // (ADR-9e56318631f3): the verifiers run in the work tree, the scope hash is
    // taken there, and the `commit:` proof names a commit of it. Asked here, so
    // that a work tree that is no repository is refused before a verifier has
    // run rather than after, and named as the work tree rather than reported as
    // a corpus that is plainly a repository.
    crate::git::ensure_worktree_usable(repo)?;

    // HEAD is derived: the task this agent holds a live claim on. An explicit
    // id is allowed but redundant, and must match — it is never a way to act on
    // somebody else's task (§4).
    let (id, held) = resolve_head(
        &repo.corpus,
        &store,
        inv.positionals.first(),
        identity,
        cfg.claim_ttl_max,
    )?;
    let loaded = store.load(&id)?;
    let base_version = version_of(&loaded.entity);
    let Entity::Task(mut task) = loaded.entity else {
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{id} is not a task"),
        ));
    };

    let criteria = task.done_criteria.clone().unwrap_or_default();
    let Record::Claim(claim_record) = &held.record else {
        return Err(CliError::new(
            ExitCode::Unavailable,
            format!("{id} carries a completion record, not a claim"),
        )
        .with_hint("ank context"));
    };

    // Before anything runs. A criterion weakened after the claim is a code 6,
    // and the verifiers never start: running them would lend the transition a
    // credibility the anchor has already withdrawn.
    check_frozen_criteria(&id, &criteria, claim_record)?;

    // The claim record's other hash, and until now the decorative one. Before
    // anything runs for the same reason: an agent told a new rule landed over
    // these files should hear it before it spends a minute on verifiers, not
    // after the transition is already written.
    //
    // One index for the verb: opened here for the constraints bearing on the
    // scope, and brought up to date again before the entry below is numbered,
    // since the verifiers run in between and a minute is long enough for the
    // corpus to move (TASK-8654f0c81393).
    let mut index = crate::index::Index::open(&repo.ank)?;
    warn_on_constraint_drift(&store, &index, repo, &task, claim_record, inv.style());
    warn_on_peer_drift(repo, cfg, &task, claim_record, inv.style());

    let declared: Vec<String> = task.verify.clone();

    // The work tree listed and hashed once, before anything runs: the keys of
    // the verifiers are taken from it, and so is the line naming what the
    // branch changed outside the scope, whose files it hashes in the same
    // process (TASK-64f941335624). Only where verifiers are declared, since
    // that is where the listing is already paid for: a close on a typed proof
    // would pay three processes for it, so there the line names what the
    // branch committed and nothing the work tree holds uncommitted.
    let outside = OutsideScope::new(repo, &task.scope);
    let defs: Option<Vec<(&str, &crate::config::Verifier)>> = declared
        .iter()
        .map(|n| cfg.verifier(n).map(|v| (n.as_str(), v)))
        .collect();
    let snap = (!declared.is_empty())
        .then(|| {
            verify::snapshot(&repo.worktree, defs.as_deref().unwrap_or(&[]), |p| {
                outside.holds(p)
            })
        })
        .flatten();

    // The commit the close is made on, resolved on whichever road below
    // before anything is written, and handed to the completion record.
    let head: String;
    let proofs = if declared.is_empty() {
        let usage = ProofUsage {
            command: "ank done".to_string(),
            purpose: format!("move {id} to done"),
        };
        let proof = submitted_proof(inv, &repo.worktree, &usage, Some(&criteria))?;
        head = commit_at(&repo.worktree)?;
        vec![proof]
    } else {
        if inv.value("--proof").is_some() {
            return Err(CliError::new(
                ExitCode::Proof,
                format!(
                    "{id} declares verifiers ({}), so --proof is refused",
                    declared.join(", ")
                ),
            )
            .with_hint("ank done"));
        }
        // The commit the close is made on, asked before a single verifier
        // runs: the completion record names one and every proof below carries
        // it, so a repository with none can only end in a refusal, and it used
        // to reach it last, with the verifiers run, the file written done and
        // one more proof for every retry (#870). The question the verifiers
        // used to ask themselves, so this road pays no process for it.
        head = commit_at(&repo.worktree)?;
        let ran = run_verifiers(
            repo,
            &head,
            cfg,
            &declared,
            &task.scope,
            &criteria,
            &id,
            snap.as_ref(),
            Reuse {
                identity,
                fresh: inv.has("--fresh"),
            },
            inv.style(),
        )?;
        match ran {
            Ok(proofs) => proofs,
            Err(failed) => {
                // A refusal with a document: the error itself goes to
                // standard error as every refusal does, and a parser reading
                // stdout learns which verifier said no and where its output
                // was kept (TASK-69006ffa955e).
                if inv.json() {
                    let kept = failed.kept.as_ref().map(|p| p.display().to_string());
                    let doc = crate::json::Obj::document()
                        .str("task", &id.to_string())
                        .str("failed", &failed.verifier)
                        .opt_str("output", kept.as_deref())
                        .finish();
                    let _ = writeln!(out, "{doc}");
                }
                return Err(failed.error);
            }
        }
    };

    // The completion record names the corpus's commit, which is the work
    // tree's unless --worktree separated them (ADR-9e56318631f3): asked there
    // too before anything is written, and only then.
    let corpus_head = if repo.corpus == repo.worktree {
        head
    } else {
        commit_at(&repo.corpus)?
    };

    // Durable state first, the ref second. A file written and a ref left behind
    // is recoverable by re-running; a ref moved to completed over a file that
    // never took would hide a task nobody can pick up again.
    task.status = TaskStatus::Done;
    task.proof.extend(proofs.iter().cloned());
    let finished = Entity::Task(task.clone());
    store.write(&finished, base_version)?;
    // The entry after the transition, never before it: an entry claiming a
    // completion that the compare-and-swap refused would be a trace of
    // something that did not happen (ADR-25f977377fa0).
    index.refresh()?;
    crate::entries::record(
        &store,
        &index,
        &finished,
        identity,
        &claim::now_utc(),
        &done_message(&proofs),
    )?;
    // The entries about the task leave the hot corpus in the same act, the
    // closing one having been born in the archive (ADR-302efb9c5e40).
    crate::entries::archive_about(&store, &finished)?;

    let (completed, sync) = claim::complete_on(&repo.corpus, &id, identity, corpus_head)?;
    // A completion that did not reach the remote closes the window it exists
    // for in this clone only (§7). On standard error, beside the constraint
    // drift warning and for the same reason: it is not the answer, and `done
    // --json` is a parser's input.
    if let Some(w) = sync.warning() {
        crate::cli::warn(inv.style().on_stderr(), &w.to_string(), &[], None);
    }

    // Named and never refused: a scope widened in the work is a fact for the
    // reader of the close, not a reason to withhold it (TASK-64f941335624).
    let changed_outside = outside.changed(repo, cfg, snap.as_ref());
    if !changed_outside.is_empty() {
        crate::cli::warn(
            inv.style().on_stderr(),
            &format!(
                "changed outside the scope of {id}: {}",
                changed_outside.join(", ")
            ),
            &[],
            Some(&id.to_string()),
        );
    }

    if inv.json() {
        let doc = crate::json::Obj::document()
            .str("task", &id.to_string())
            .str("status", "done")
            .str("commit", &completed.commit)
            // Null on a detached HEAD, and not the empty string: the branch a
            // completion was made on is a fact a caller may not have.
            .opt_str("branch", completed.branch.as_deref())
            .num("proofs", proofs.len())
            .strings("outside_scope", &changed_outside)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        for p in &proofs {
            let _ = writeln!(
                out,
                "proof recorded: {} -> {}{}",
                p.verifier.as_deref().unwrap_or(p.proof_type.as_str()),
                p.reference,
                p.tree
                    .as_ref()
                    .map(|t| format!("  ({t})"))
                    .unwrap_or_default()
            );
        }
        let _ = writeln!(
            out,
            "{} -> {}",
            inv.style().id(&id.to_string()),
            // Through `landed`, not `green`: the colour of a landing state is
            // the colour of its marker, and one table answers both (§4).
            inv.style().landed("done")
        );
    }
    Ok(ExitCode::Ok)
}

/// Which files of the work tree a close names as changed outside the task's
/// scope: those its globs do not match, matched as the scope hash matches
/// them, and none under the corpus, which `claim` and `done` write themselves.
struct OutsideScope {
    scope: Option<ScopeSet>,
    corpus: Option<String>,
}

impl OutsideScope {
    fn new(repo: &Repo, scope: &[String]) -> OutsideScope {
        let corpus = repo
            .ank
            .strip_prefix(&repo.worktree)
            .ok()
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .filter(|r| !r.is_empty());
        OutsideScope {
            scope: ScopeSet::new(scope).ok(),
            corpus,
        }
    }

    fn holds(&self, path: &str) -> bool {
        let Some(scope) = &self.scope else {
            return false;
        };
        let in_corpus = self.corpus.as_deref().is_some_and(|c| {
            path.strip_prefix(c)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        !in_corpus && !scope.matches(path)
    }

    /// The files outside the scope the branch changed since it left the
    /// default branch, committed or not, sorted.
    ///
    /// **Three git processes over what `done` already starts**
    /// (ADR-cc65f1388a71): one `merge-base` against the newer of the default
    /// branch and its remote-tracking twin and one `diff-tree` for what the
    /// branch committed since (TASK-30538cb58857), and one `cat-file --batch-check` for what HEAD records of the
    /// files the snapshot already hashed. A file is changed in the work tree
    /// when HEAD does not carry it, when its blob differs, or when it is gone.
    /// Whatever git cannot answer is left out rather than guessed.
    fn changed(&self, repo: &Repo, cfg: &Config, snap: Option<&verify::Snapshot>) -> Vec<String> {
        let mut changed = std::collections::BTreeSet::new();
        // The configured default branch and its remote-tracking twin, the
        // newer of which is the base, or the remote's HEAD read as a revision,
        // which costs no symbolic-ref of its own.
        let revs: Vec<String> = match cfg.default_branch.as_deref().map(str::trim) {
            Some(d) if !d.is_empty() => vec![d.to_string(), format!("refs/remotes/origin/{d}")],
            _ => vec!["refs/remotes/origin/HEAD".to_string()],
        };
        if let Some(files) = git::committed_since(&repo.worktree, &revs) {
            changed.extend(files.into_iter().filter(|p| self.holds(p)));
        }
        if let Some(snap) = snap {
            let candidates: Vec<(&str, &str)> = snap
                .files
                .iter()
                .zip(&snap.blob)
                .filter_map(|(p, b)| Some((p.as_str(), b.as_deref()?)))
                .filter(|(p, _)| self.holds(p))
                .collect();
            let paths: Vec<&str> = candidates.iter().map(|(p, _)| *p).collect();
            if let Ok(head) = git::head_blobs(&repo.worktree, &paths) {
                for ((p, now), then) in candidates.iter().zip(head) {
                    if then.as_deref() != Some(*now) {
                        changed.insert(p.to_string());
                    }
                }
            }
            changed.extend(snap.deleted.iter().filter(|p| self.holds(p)).cloned());
        }
        changed.into_iter().collect()
    }
}

fn done_message(proofs: &[Proof]) -> String {
    let refs: Vec<String> = proofs
        .iter()
        .map(|p| format!("{}:{}", p.proof_type.as_str(), p.reference))
        .collect();
    format!("done, proof {}", refs.join(" "))
}

/// Whether a message is the record [`done_message`] writes at a close: the
/// binary's words and nobody's, which `recall --task` leaves out of LOGS IN
/// THIS SCOPE (TASK-ace613a2e9e9). Beside its writer, so the two shapes move
/// together.
pub(crate) fn is_done_record(message: &str) -> bool {
    message.starts_with("done, proof ")
}

/// The task this agent may finish. An id given explicitly must match HEAD,
/// otherwise code 6: the optional id exists for explicitness in scripts, never
/// as a way to act on another agent's task (§4).
///
/// **A lapsed claim nobody took over is retaken here, before anything runs**
/// (§3). A CI wait outlasts a thirty-minute lease more often than not, and
/// `done` is exactly the command that follows one — refusing there made the
/// nominal return-after-expiry a dead end (TASK-5bd23835d5a0). Taken back
/// *first*, rather than relying on the compare-and-swap at completion, so the
/// verifiers do not run for ten minutes on a task another agent is free to
/// claim underneath them.
fn resolve_head(
    cwd: &Path,
    store: &Store,
    given: Option<&String>,
    identity: &str,
    cap: std::time::Duration,
) -> Result<(EntityId, Held)> {
    let Some(head) = claim::on_task(cwd, identity)? else {
        return Err(
            CliError::new(ExitCode::Transition, "no task in progress for this agent")
                .with_hint("ank context"),
        );
    };
    let standing = match given {
        Some(given) => {
            let asked = store.resolve(given)?;
            if asked == head.id {
                head
            } else {
                // Not "must equal HEAD" any more, but "a task this agent holds
                // a live claim on" (§4). The refusal is what it costs, not a
                // flag, and it is unchanged for an id this agent does not hold.
                claim::standing_on(cwd, identity, &asked)?.ok_or_else(|| {
                    CliError::new(
                        ExitCode::Transition,
                        format!("{asked} is not the task in progress ({})", head.id),
                    )
                    .with_hint(format!("ank done {}", head.id))
                })?
            }
        }
        None => {
            // **The sharp one.** `log` writes an entry another entry corrects
            // and `release` hands back a task that can be claimed again;
            // `done` cannot be undone by running it again. An agent that meant
            // the task it claimed a minute ago and got the one it claimed an
            // hour ago finds a task marked done, carrying a proof, whose work
            // was never verified — so where the other two name the choice and
            // act, this refuses and lets the caller name it (§3).
            //
            // Before the retake and before a single verifier: the answer must
            // not cost ten minutes of test suite, and nothing may move on a
            // task the caller has not named.
            let also = claim::live_claims_of(cwd, identity, &head.id, claim::now_secs())?;
            if !also.is_empty() {
                let mut all: Vec<String> = vec![head.id.to_string()];
                all.extend(also.iter().map(|(id, _)| id.to_string()));
                return Err(CliError::new(
                    ExitCode::Transition,
                    format!(
                        "{} live claims on this identity, and done takes one: {}",
                        all.len(),
                        all.join(", ")
                    ),
                )
                .with_hint(format!(
                    "ank done {}   ({})",
                    head.id,
                    claim::way_out()
                )));
            }
            head
        }
    };
    if standing.lapsed && claim::retake(cwd, &standing, cap)?.cas == claim::Cas::Lost {
        // Somebody claimed it between the read and the retake. Naming them is
        // the answer §3 asks for, and it is what tells the agent its work has
        // an owner rather than a problem.
        return Err(claim::taken_over_since(cwd, &standing.id)?);
    }
    let held = claim::read(cwd, &standing.id)?.ok_or_else(|| {
        CliError::new(
            ExitCode::Environment,
            format!("the claim on {} vanished while being read", standing.id),
        )
        .with_hint("ank context")
    })?;
    Ok((standing.id, held))
}

/// The freeze, checked at the point of use. The CLI is not a gatekeeper: the
/// hash lives in the claim record, which the file's editor does not control.
/// A constraint accepted while the claim was held (§7, TASK-bfa325e55424).
///
/// The claim record carries two hashes. The criteria freeze is checked above
/// and refuses; this is the other one, and §7 says exactly what it is for: it
/// closes the long-work window, because a constraint accepted while the agent
/// works changes what applies to its scope, and `done` warns — inviting a
/// re-read of `ank context`.
///
/// Half of that was true. `check` reported the case and `done` never read
/// `ClaimRecord.constraints` at all, so the field was written at every claim,
/// carried for the whole life of the ref, and consulted only by a verb the
/// agent is not required to run. The window it left open is the one the design
/// already judged worth closing: claim, work for an hour, a rule lands over the
/// scope meanwhile, and the transition completes in silence.
///
/// **It warns and never blocks.** A constraint that landed after the work
/// started does not necessarily concern work already finished, and refusing
/// would punish exactly the case §7 singles out.
///
/// **On standard error**, unlike the `running:` lines beside it. Those already
/// make `done --json` unparseable, which §4 forbids and which is a defect of
/// its own; adding a second line to stdout would deepen it to say something no
/// parser asked for.
///
/// A constraint set that cannot be computed says nothing rather than guessing:
/// this is an advisory read, and failing a `done` over it would be the blocking
/// this is explicitly not.
fn warn_on_constraint_drift(
    store: &Store,
    index: &crate::index::Index,
    repo: &Repo,
    task: &ank_core::Task,
    claim: &ClaimRecord,
    style: crate::style::Style,
) {
    let Ok(applicable) = claim::applicable_constraints(store, index, repo, task) else {
        return;
    };
    if claim::constraints_hash(&applicable) == claim.constraints {
        return;
    }
    let style = style.on_stderr();
    crate::cli::warn(
        style,
        &format!(
            "constraints over this scope changed while the claim was held ({} bind it now)",
            applicable.len()
        ),
        &["ank context"],
        None,
    );
}

/// The peer constraints added, changed or retired since the claim
/// (ADR-50952ba5e226), one line per peer naming each by `<id>@<peer>` and the
/// two commits read.
///
/// **Stated, never refused.** A merge in another repository is not this
/// executor's fault, and it is a fact the reviewer of the close should read.
/// On standard error, beside the local drift warning and for its reasons.
///
/// A claim taken before peers were recorded carries none, and every peer
/// constraint then reads as added: true of what that claim was shown, which
/// was nothing from a peer.
fn warn_on_peer_drift(
    repo: &Repo,
    cfg: &crate::config::Config,
    task: &ank_core::Task,
    claim: &ClaimRecord,
    style: crate::style::Style,
) {
    let mut ignored = Vec::new();
    let now: Vec<claim::PeerSeen> =
        crate::context::peer_bearing(repo, cfg, &task.scope, &mut ignored)
            .iter()
            .map(|s| s.seen())
            .collect();
    let lines = peer_drift(&claim.peers, &now);
    if lines.is_empty() {
        return;
    }
    let style = style.on_stderr();
    crate::cli::warn_all(style, &lines, &["ank context"]);
}

/// What moved between two readings of the peers, one line per peer that moved.
fn peer_drift(then: &[claim::PeerSeen], now: &[claim::PeerSeen]) -> Vec<String> {
    let empty = std::collections::BTreeMap::new();
    let mut names: Vec<&str> = then.iter().chain(now).map(|p| p.peer.as_str()).collect();
    names.sort();
    names.dedup();
    let mut out = Vec::new();
    for name in names {
        let before = then.iter().find(|p| p.peer == name);
        let after = now.iter().find(|p| p.peer == name);
        let was = before.map_or(&empty, |p| &p.constraints);
        let is = after.map_or(&empty, |p| &p.constraints);
        let at = |id: &String| format!("{id}@{name}");
        let retired: Vec<String> = was
            .keys()
            .filter(|id| !is.contains_key(*id))
            .map(at)
            .collect();
        let added: Vec<String> = is
            .keys()
            .filter(|id| !was.contains_key(*id))
            .map(at)
            .collect();
        let changed: Vec<String> = was
            .iter()
            .filter(|(id, h)| is.get(*id).is_some_and(|n| n != *h))
            .map(|(id, _)| at(id))
            .collect();
        if retired.is_empty() && added.is_empty() && changed.is_empty() {
            continue;
        }
        let commit = |p: Option<&claim::PeerSeen>| {
            p.map_or("nothing".to_string(), |p| {
                p.commit[..p.commit.len().min(12)].to_string()
            })
        };
        let mut parts = Vec::new();
        for (what, ids) in [("retired", retired), ("changed", changed), ("added", added)] {
            if !ids.is_empty() {
                parts.push(format!("{what} {}", ids.join(", ")));
            }
        }
        out.push(format!(
            "peer constraints over this scope moved since the claim ({name} {} -> {}): {}",
            commit(before),
            commit(after),
            parts.join("; ")
        ));
    }
    out
}

fn check_frozen_criteria(id: &EntityId, criteria: &str, claim: &ClaimRecord) -> Result<()> {
    if criteria.trim().is_empty() {
        return Err(
            CliError::new(ExitCode::Prerequisite, format!("{id} has no done_criteria"))
                .with_hint("ank context"),
        );
    }
    if !verify_frozen(criteria, &claim.criteria) {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "done_criteria of {id} changed since the claim (claimed {}, now {})",
                claim.criteria,
                freeze_hash_short(criteria)
            ),
        )
        .with_hint(format!("git diff -- .ank/entities/{id}.md")));
    }
    Ok(())
}

/// Who is running `done`, and whether it may reuse what already ran
/// (ADR-a2faf59f6ce0): `--fresh` reuses nothing.
struct Reuse<'a> {
    identity: &'a str,
    fresh: bool,
}

/// Runs the declared verifiers and gathers one proof each.
///
/// **A verifier whose key has a passing run in the registry is not run**
/// (ADR-a2faf59f6ce0): its entry is the one that run produced, keeping its
/// reference and its route, with `reused: local` and the identity that ran it,
/// so it never reads as an execution for this task. Every run this does start
/// is recorded there, pass or fail, before the verdict is acted on: the pass
/// of one verifier is exactly what the next `done` after a failure of another
/// wants to find.
///
/// **It takes no writer**, and that is the point rather than an accident: the
/// progress it reports goes to standard error, so a function with no way to
/// reach stdout cannot put a line ahead of the JSON document `done` prints
/// there (§4, TASK-2eefcdd80124).
#[allow(clippy::too_many_arguments)]
fn run_verifiers(
    repo: &Repo,
    head: &str,
    cfg: &Config,
    declared: &[String],
    scope: &[String],
    criteria: &str,
    id: &EntityId,
    snap: Option<&verify::Snapshot>,
    reuse: Reuse,
    style: crate::style::Style,
) -> Result<std::result::Result<Vec<Proof>, Failed>> {
    let tree = scope_hash(&repo.worktree, scope);
    let criteria_hash = freeze_hash_short(criteria);

    // The keys, taken over the tree before anything runs: what a verifier is
    // recorded against is the content it was started on. Only when every name
    // is declared -- an undeclared one is refused below, as it always was.
    let defs: Option<Vec<(&str, &crate::config::Verifier)>> = declared
        .iter()
        .map(|n| cfg.verifier(n).map(|v| (n.as_str(), v)))
        .collect();
    let registry = verify::registry(&repo.worktree);
    let keys = defs
        .as_deref()
        .zip(registry.as_ref())
        .and_then(|(defs, _)| verify::keys_of(snap?, defs));
    let now = claim::now_secs();
    let reused: Vec<Option<verify::Run>> = declared
        .iter()
        .enumerate()
        .map(|(i, _)| {
            if reuse.fresh {
                return None;
            }
            let (dir, key) = (registry.as_ref()?, keys.as_ref()?.get(i)?);
            verify::reusable(dir, key, now, cfg.reuse_max_age)
        })
        .collect();
    let to_run: Vec<String> = declared
        .iter()
        .zip(&reused)
        .filter(|(_, r)| r.is_none())
        .map(|(n, _)| n.clone())
        .collect();

    // Side by side, at most `verifier_jobs` at once (TASK-26eab418555a), the
    // one that cost least last time first, and the first failure *in time* is
    // the answer (TASK-5733fc48b9b5): nothing starts after it and whatever is
    // running is killed, so a cheap failure never waits behind an expensive
    // verifier declared before it.
    let task = id.to_string();
    // One task's verifiers at a time per repository (ADR-eab130f731f3), held
    // until every one of them has finished. Nothing to run, nothing to hold: a
    // close whose verifiers are all reused never waits behind another.
    let lock = (cfg.verifier_lock && !to_run.is_empty())
        .then(|| verify::take_verifier_lock(&repo.worktree, &task, reuse.identity))
        .flatten();
    // What every run is told (ADR-ebe85b3aa79d): the task, its scope, and the
    // base the branch left the default one at.
    let base = verify::default_base(&repo.worktree, cfg);
    let ctx = verify::RunContext {
        task: Some(&task),
        scope,
        base: base.as_deref(),
    };
    let Ran {
        outcomes,
        first_failure,
    } = run_concurrently(
        repo,
        cfg,
        &to_run,
        &task,
        Some(&task),
        ctx,
        cfg.verifier_jobs(),
    );
    drop(lock);

    // Recorded before the verdict, every run that finished, the failure
    // included: exit 9 never reaches here, since it is an error and not an
    // outcome, and a verifier killed because another failed has no answer.
    if let (Some(dir), Some(keys)) = (&registry, &keys) {
        let ran: Vec<&verify::RunKey> = declared
            .iter()
            .zip(keys)
            .filter(|(n, _)| to_run.contains(n))
            .map(|(_, k)| k)
            .collect();
        verify::record_outcomes(dir, &ran, &outcomes, reuse.identity, head, style);
    }

    // The failure first, if there is one: the proofs gathered beside it are
    // discarded with the transition, since a partial verification anchors
    // nothing, and the lines printed are what finished, in declared order,
    // with the failure last.
    let mut outcomes: Vec<Option<Result<Option<verify::Outcome>>>> =
        outcomes.into_iter().map(Some).collect();
    let failure = first_failure.map(|i| (to_run[i].clone(), outcomes[i].take()));
    let mut ran = to_run.iter().zip(outcomes);
    let mut proofs = Vec::new();
    for (name, reused) in declared.iter().zip(reused) {
        if let Some(run) = reused {
            // A pass answers the failure kept before it, reused or not.
            if let Some(path) = verify::kept_output(&repo.worktree, &task, name) {
                let _ = std::fs::remove_file(path);
            }
            eprintln!(
                "running: {name} ... {} (local, by {})",
                style.on_stderr().green("reused"),
                run.by
            );
            proofs.push(Proof {
                proof_type: ProofType::Test,
                reference: run.reference,
                tree: tree.clone(),
                criteria: Some(criteria_hash.clone()),
                verifier: Some(run.key.verifier),
                // The route of the run that produced it: no new route enters
                // the trust hierarchy, and `reused` with `by` says the rest.
                via: Some(ProofVia::Verifier),
                reused: Some("local".to_string()),
                by: Some(run.by),
            });
            continue;
        }
        let outcome = match ran.next().and_then(|(_, o)| o) {
            // The failure, taken out above, one killed or never started
            // because of it, or one that could not run after it, too late to
            // be the answer: none has a line here.
            None | Some(Ok(None)) | Some(Err(_)) => continue,
            Some(Ok(Some(outcome))) => outcome,
        };
        let def = cfg
            .verifier(name)
            .expect("an undeclared verifier never ran");
        // Progress, and therefore standard error: it is not part of the answer,
        // and §4 requires `--json` to leave stdout byte-for-byte what a
        // caller's parser reads. This line used to precede the JSON document on
        // stdout, so `ank done --json | <parser>` failed on its first line
        // (TASK-2eefcdd80124). Unconditional rather than gated on `--json`,
        // because a gate at each printing site is one more chance to forget
        // one, and progress belongs on stderr for a human too. Printed here, in
        // declared order and once all have finished, rather than as each
        // finishes: the lines read as the sequential run's did.
        verify::print_progress(name, &outcome, style);
        proofs.push(Proof {
            proof_type: ProofType::Test,
            reference: outcome.reference(head, false),
            tree: tree.clone(),
            criteria: Some(criteria_hash.clone()),
            verifier: Some(verify::definition_ref(name, def)),
            // Ank ran this one itself, which is the whole claim the entry
            // makes (ADR-b6b69053a47b). Recorded as data rather than left to
            // be inferred from `verifier` being set: a reader deriving the
            // route from another field is a second rule free to disagree with
            // this one.
            via: Some(ProofVia::Verifier),
            reused: None,
            by: None,
        });
    }
    let Some((name, failed)) = failure else {
        return Ok(Ok(proofs));
    };
    let outcome = match failed {
        Some(Err(e)) => return Err(e),
        Some(Ok(Some(outcome))) => outcome,
        _ => unreachable!("the first failure is a verifier that answered no"),
    };
    let def = cfg
        .verifier(&name)
        .expect("an undeclared verifier is an error, never a failure");
    verify::print_progress(&name, &outcome, style);
    // The tail first and the refusal last, so the line naming the verifier and
    // the command to rerun it is the last a reader sees.
    for line in &outcome.tail {
        eprintln!("  {line}");
    }
    if let Some(path) = &outcome.kept {
        eprintln!("output kept: {}", path.display());
    }
    Ok(Err(Failed {
        error: verify::failure(&outcome, &def.run),
        verifier: name,
        kept: outcome.kept.clone(),
    }))
}

/// A verifier that ran and said no: the code 5 to return, and what `done
/// --json` says about it first.
struct Failed {
    error: CliError,
    verifier: String,
    kept: Option<std::path::PathBuf>,
}

/// What [`run_concurrently`] hands back: one result per verifier, in declared
/// order, and which of them failed first in time.
pub(crate) struct Ran {
    /// `Ok(None)` is a verifier that was not started, or was killed, because
    /// another had already failed.
    pub outcomes: Vec<Result<Option<verify::Outcome>>>,
    /// The index, in declared order, of the first verifier to fail in time:
    /// the one reported, whatever was declared before it.
    pub first_failure: Option<usize>,
}

/// Runs `declared` on at most `jobs` threads, starting them in the order the
/// registry says is cheapest (TASK-5733fc48b9b5), and hands back one result per
/// verifier, in declared order.
///
/// **The first failure in time stops the rest.** Nothing is started after it,
/// and whatever is running is killed, its process tree with it: a killed
/// verifier has no answer, so it is recorded as nothing and the next `done`
/// runs it again. That policy was measured against letting the others finish
/// and recording them, over the fail-fix-retry cycle, and cost less (the log of
/// TASK-5733fc48b9b5): a fix usually moves the key of the very verifiers a
/// let-run would have recorded, so their recording is thrown away.
///
/// `owner` names who declared the list, in the refusal for a name the
/// configuration does not hold: a task for `done`, never anything for `verify`,
/// whose list is read off the configuration itself.
///
/// `keep_for` is the task whose failing outputs are kept under
/// [`verify::kept_output`]; `verify` keeps none, since it closes nothing.
pub(crate) fn run_concurrently(
    repo: &Repo,
    cfg: &Config,
    declared: &[String],
    owner: &str,
    keep_for: Option<&str>,
    ctx: verify::RunContext,
    jobs: usize,
) -> Ran {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    // The cheapest known first, by what each cost the last time it ran here;
    // unknown after known, declared order for ties and unknowns.
    let order = match verify::registry(&repo.worktree) {
        Some(dir) if declared.len() > 1 => {
            verify::cheapest_first(&verify::last_durations(&dir, declared))
        }
        _ => (0..declared.len()).collect(),
    };

    // The declared index of the first verifier to fail in time, `MAX` while
    // none has.
    let failed = AtomicUsize::new(usize::MAX);
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Result<Option<verify::Outcome>>>>> =
        declared.iter().map(|_| Mutex::new(None)).collect();

    let work = || {
        while let Some(&i) = order.get(next.fetch_add(1, Ordering::SeqCst)) {
            let name = &declared[i];
            let stop = || failed.load(Ordering::SeqCst) != usize::MAX;
            let result = if stop() {
                Ok(None)
            } else if let Some(def) = cfg.verifier(name) {
                let keep =
                    keep_for.and_then(|task| verify::kept_output(&repo.worktree, task, name));
                verify::run_until(&repo.worktree, name, def, ctx, keep.as_deref(), &stop)
            } else {
                // Not the agent's code failing: the corpus references a verifier
                // the configuration does not declare.
                Err(CliError::new(
                    ExitCode::Environment,
                    format!("{owner} declares verifier '{name}', absent from config.yml"),
                )
                .with_hint(format!("ank config verifiers.{name}.run \"<command>\"")))
            };
            if !matches!(result, Ok(Some(ref o)) if o.ok) && !matches!(result, Ok(None)) {
                // Only the first to get here is the answer; a later failure was
                // already too late to be it.
                let _ = failed.compare_exchange(usize::MAX, i, Ordering::SeqCst, Ordering::SeqCst);
            }
            *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        }
    };

    std::thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, declared.len().max(1)) {
            scope.spawn(work);
        }
    });

    let first_failure = Some(failed.into_inner()).filter(|&i| i != usize::MAX);
    let outcomes = slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or(Ok(None))
        })
        .collect();
    Ran {
        outcomes,
        first_failure,
    }
}

/// The full object id of the commit `dir` has checked out, or the refusal
/// naming the commit `done` needs: a repository where HEAD names no commit yet
/// has nothing for a completion to be made on (#870).
fn commit_at(dir: &Path) -> Result<String> {
    let out = git::output(dir, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || oid.is_empty() {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "HEAD names no commit in {}: done needs a commit to record the close on",
                dir.display()
            ),
        )
        .with_hint("git commit"));
    }
    Ok(oid)
}

/// How a caller of [`submitted_proof`] names itself in the hints that parser
/// emits.
///
/// The grammar is one thing and the next command is another. §4 is explicit
/// that a hint is the exact command to run, and `ank done --proof commit:<sha>`
/// is not the command an `attest` caller needs — a shared parser emitting a
/// generic hint would trade a real duplication for a broken error surface.
/// So the caller supplies its own, and only its own.
pub struct ProofUsage {
    /// The command up to `--proof`: `ank done`, or `ank attest TASK-8f3a`.
    pub command: String,
    /// What the proof is required *for*, completing "proof required to ...".
    pub purpose: String,
}

/// The `<type>:<ref>` grammar of `--proof`, parsed in one place.
///
/// Two callers: `done`, on the path taken only by a task that declares no
/// verifier, and `attest`, which records a proof made elsewhere. `attest` was
/// written with a copy of this because the original was private and widening it
/// was outside TASK-1f4f7b57039b's scope, and the failure mode was never the
/// duplication itself — it was the drift. The day one copy learned a new proof
/// type, or stopped checking a commit against git, nothing made the other
/// follow, and two verbs disagreeing about what a proof *is* would be a worse
/// defect than the copy.
///
/// `criteria` is optional because the two callers differ there and the
/// difference is real: `done` always holds the frozen criterion it just
/// verified, while `attest` records against whatever the finished task carries,
/// which may be nothing.
pub fn submitted_proof(
    inv: &Invocation,
    cwd: &Path,
    usage: &ProofUsage,
    criteria: Option<&str>,
) -> Result<Proof> {
    let ProofUsage { command, purpose } = usage;

    // The hint names a proof the caller already holds. `test:<ci-run-ref>` sent
    // the reader to push, wait for a pipeline and copy a run id back, which is
    // two CI waits per task and the practice TASK-2dff950e5d51 ended: the
    // pipeline attests the run itself. `commit:<sha>` is a proof the caller has
    // in hand, and the one type Ank checks against git — the same one the other
    // three hints in this function already name.
    let Some(raw) = inv.value("--proof") else {
        return Err(
            CliError::new(ExitCode::Proof, format!("proof required to {purpose}"))
                .with_hint(format!("{command} --proof commit:<sha>")),
        );
    };
    let (kind, reference) = raw.split_once(':').ok_or_else(|| {
        CliError::new(
            ExitCode::Proof,
            format!("unreadable proof '{raw}', expected <type>:<ref>"),
        )
        .with_hint(format!("{command} --proof commit:<sha>"))
    })?;
    let proof_type = parse_proof_type(kind).ok_or_else(|| {
        CliError::new(ExitCode::Proof, format!("unknown proof type '{kind}'")).with_hint(format!(
            "{command} --proof commit|test|human-review|assertion:<ref>"
        ))
    })?;
    if reference.trim().is_empty() {
        return Err(CliError::new(
            ExitCode::Proof,
            format!("proof '{raw}' carries no reference"),
        )
        .with_hint(format!("{command} --proof commit:<sha>")));
    }

    // Ank validates what it can. A commit is checkable by anyone with git, so
    // it is checked here rather than trusted; an assertion anchors nothing and
    // is recorded as it stands, visible as weak to `check`.
    //
    // And it is stored as the object it resolved to, never as the name typed:
    // `HEAD`, `HEAD~0` or a branch is checked here and then moves, and a proof
    // kept as the name would come to point at whatever the branch reached next
    // (#871). The same answer as the check, so it costs no process.
    let mut reference = reference.trim().to_string();
    if proof_type == ProofType::Commit {
        let spec = format!("{reference}^{{commit}}");
        let args = ["rev-parse", "--verify", "--quiet", spec.as_str()];
        let out = git::output(cwd, &args)?;
        let oid = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !out.status.success() || oid.is_empty() {
            return Err(CliError::new(
                ExitCode::Proof,
                format!("commit {reference} not found in this repository"),
            )
            .with_hint(format!("git log --oneline -1 {reference}")));
        }
        reference = oid;
    }

    Ok(Proof {
        proof_type,
        reference,
        tree: None,
        criteria: criteria.map(freeze_hash_short),
        verifier: None,
        // A caller typed this, whatever its type, and the entry says so
        // (ADR-b6b69053a47b). `attest --detached` is the one path that
        // overwrites it, because there the entry leaves for a ref instead of a
        // file and the route it takes is what makes it a third-party
        // statement. Nothing here is refused: the record is what changes.
        via: Some(ProofVia::Submitted),
        reused: None,
        by: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ank_core::{serialize_entity, CriteriaBy, Task};
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    struct Temp(PathBuf);

    impl Temp {
        fn new(verifiers: &str) -> Temp {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "ank-done-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(p.join(".ank/entities")).unwrap();
            let t = Temp(p);
            for args in [
                vec!["init", "-q", "-b", "main"],
                vec!["config", "user.email", "test@ank.local"],
                vec!["config", "user.name", "Test"],
                vec!["config", "core.autocrlf", "false"],
                // Signing off at creation, not at each commit
                // (TASK-40a972e98a9a).
                vec!["config", "commit.gpgsign", "false"],
                vec!["config", "tag.gpgsign", "false"],
                // Maintenance off, because git is otherwise free to repack a
                // fixture between two reads of it (TASK-fc6bef21e268).
                vec!["config", "gc.auto", "0"],
                vec!["config", "maintenance.auto", "false"],
            ] {
                assert!(Command::new("git")
                    .current_dir(&t.0)
                    .args(&args)
                    .status()
                    .unwrap()
                    .success());
            }
            std::fs::write(
                t.0.join(".ank/config.yml"),
                format!("schema: 1\nclaim_ttl_max: 2h\ndefault_branch: main\n{verifiers}"),
            )
            .unwrap();
            std::fs::write(t.0.join("seed.txt"), "x").unwrap();
            t.commit();
            t
        }

        fn commit(&self) {
            for args in [vec!["add", "-A"], vec!["commit", "-qm", "seed"]] {
                Command::new("git")
                    .current_dir(&self.0)
                    .args(&args)
                    .status()
                    .unwrap();
            }
        }

        fn repo(&self) -> Repo {
            Repo {
                corpus: self.0.clone(),
                worktree: self.0.clone(),
                ank: self.0.join(".ank"),
            }
        }

        fn cfg(&self) -> Config {
            crate::config::load(&self.repo().config_path()).unwrap()
        }

        fn store(&self) -> Store {
            Store::new(self.0.join(".ank"))
        }

        fn seed(&self, verify: &[&str]) -> EntityId {
            let id = EntityId::parse("TASK-000000000001").unwrap();
            let task = Task {
                id: id.clone(),
                slug: Some("example".into()),
                title: "Example task".into(),
                created: "2026-07-28T00:00:00Z".into(),
                author: None,
                status: TaskStatus::Open,
                scope: vec!["src/**".into()],
                blocked_by: vec![],
                peer_blocked_by: vec![],
                done_criteria: Some("A verifiable criterion.\n".into()),
                criteria_by: Some(CriteriaBy::Creator),
                verify: verify.iter().map(|v| v.to_string()).collect(),
                method: None,
                proof: vec![],
                verified: Vec::new(),
                schema: 1,
                version: 1,
                body: "\nBody.\n".into(),
            };
            std::fs::write(
                self.0.join(".ank/entities/TASK-000000000001.md"),
                serialize_entity(&Entity::Task(task)),
            )
            .unwrap();
            id
        }

        fn claim(&self, id: &EntityId, who: &str) {
            let Entity::Task(task) = self.store().load(id).unwrap().entity else {
                panic!("not a task")
            };
            let criteria = freeze_hash_short(task.done_criteria.as_deref().unwrap_or(""));
            claim::acquire(
                &self.0,
                &task,
                who,
                Duration::from_secs(1800),
                &criteria,
                "ddddeeeeffff",
                None,
            )
            .unwrap();
            let mut moved = task;
            moved.status = TaskStatus::InProgress;
            self.store().write(&Entity::Task(moved), 1).unwrap();
        }

        fn done(&self, args: &[&str], who: &str) -> Result<String> {
            let argv: Vec<String> = std::iter::once("done".to_string())
                .chain(args.iter().map(|a| a.to_string()))
                .collect();
            let inv = crate::cli::parse(&argv).unwrap();
            let mut out = Vec::new();
            run(&inv, &self.repo(), &self.cfg(), who, &mut out)?;
            Ok(String::from_utf8_lossy(&out).to_string())
        }

        fn task(&self) -> Task {
            let id = EntityId::parse("TASK-000000000001").unwrap();
            match self.store().load(&id).unwrap().entity {
                Entity::Task(t) => t,
                _ => panic!("not a task"),
            }
        }

        /// The log as a reader gets it, from wherever this entity keeps it.
        fn log(&self) -> Vec<ank_core::LogEntry> {
            let id = EntityId::parse("TASK-000000000001").unwrap();
            let store = self.store();
            let loaded = store.load(&id).unwrap();
            let index = crate::index::Index::in_memory_with_archive(store.root()).unwrap();
            crate::entries::about(&store, &index, &loaded.entity)
                .unwrap()
                .into_iter()
                .map(|e| e.line)
                .collect()
        }

        fn record(&self) -> Option<Record> {
            let id = EntityId::parse("TASK-000000000001").unwrap();
            claim::read(&self.0, &id).unwrap().map(|h| h.record)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PASSING: &str =
        "verifiers:\n  ok-one:\n    run: echo one\n  ok-two:\n    run: echo two\n";
    const FAILING: &str = "verifiers:\n  says-no:\n    run: exit 3\n";

    #[test]
    fn every_declared_verifier_runs_and_leaves_its_own_proof() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one", "ok-two"]);
        t.claim(&id, "claude-code@ank");

        let out = t.done(&[], "claude-code@ank").unwrap();
        // The `running:` lines are no longer here to be asserted: they are
        // progress, they go to standard error, and stdout under `--json` is a
        // parser's input (TASK-2eefcdd80124). What proves the verifiers ran is
        // the proof list below; that they are *reported*, and on which stream,
        // is asserted through the binary in `tests/cli.rs`.
        assert!(
            !out.contains("running:"),
            "progress reached stdout, where a JSON document also goes: {out}"
        );

        let task = t.task();
        assert_eq!(task.status, TaskStatus::Done);
        assert_eq!(
            task.proof.len(),
            2,
            "one entry per verifier: {:?}",
            task.proof
        );
        let expected = freeze_hash_short("A verifiable criterion.\n");
        for p in &task.proof {
            assert_eq!(p.proof_type, ProofType::Test);
            assert!(p.reference.starts_with("local/"), "{:?}", p.reference);
            // The definition that ran is anchored, not the current config.
            let v = p.verifier.as_ref().expect("the definition is anchored");
            assert!(v.contains('@'), "{v}");
            assert_eq!(p.criteria.as_deref(), Some(expected.as_str()));
            assert!(p.tree.as_deref().unwrap_or("").starts_with("scope/"));
        }
        assert_ne!(
            task.proof[0].verifier, task.proof[1].verifier,
            "two verifiers, two definitions"
        );
    }

    #[test]
    fn a_task_declaring_verifiers_refuses_proof_outright() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one"]);
        t.claim(&id, "claude-code@ank");

        let err = t
            .done(&["--proof", "assertion:it works"], "claude-code@ank")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Proof, "{}", err.message);
        assert!(err.message.contains("ok-one"), "{}", err.message);
        assert_eq!(
            t.task().status,
            TaskStatus::InProgress,
            "nothing was written"
        );
    }

    #[test]
    fn a_failing_verifier_refuses_the_transition_and_leaves_the_claim_intact() {
        let t = Temp::new(FAILING);
        let id = t.seed(&["says-no"]);
        t.claim(&id, "claude-code@ank");

        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(
            err.code,
            ExitCode::Proof,
            "a verifier that ran and said no: {}",
            err.message
        );

        // The file did not move, and the ref still carries a claim -- not a
        // completion. Transforming it here would mark finished a task that is
        // not, and nobody could pick it up again.
        let task = t.task();
        assert_eq!(task.status, TaskStatus::InProgress);
        assert!(task.proof.is_empty());
        match t.record().expect("the ref survives a failed done") {
            Record::Claim(c) => assert_eq!(c.holder, "claude-code@ank"),
            other => panic!("expected the claim to be intact, got {other:?}"),
        }
    }

    #[test]
    fn a_verifier_absent_from_the_config_is_the_environment_not_a_failure() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["no-such-verifier"]);
        t.claim(&id, "claude-code@ank");

        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(err.code, ExitCode::Environment, "{}", err.message);
        assert!(err.message.contains("no-such-verifier"), "{}", err.message);
        assert_eq!(t.task().status, TaskStatus::InProgress);
    }

    #[test]
    fn the_frozen_criterion_is_checked_before_a_single_verifier_runs() {
        // A verifier that leaves a trace if it runs, so the assertion is about
        // ordering and not merely about the error.
        let marker = std::env::temp_dir().join(format!("ank-ran-{}.marker", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let t = Temp::new(&format!(
            "verifiers:\n  touches:\n    run: \"touch '{}'\"\n",
            marker.display().to_string().replace('\\', "/")
        ));
        let id = t.seed(&["touches"]);
        t.claim(&id, "claude-code@ank");

        // The criterion is weakened after the claim, which is the case the
        // anchor exists for.
        let mut task = t.task();
        task.done_criteria = Some("Anything at all.\n".into());
        t.store().write(&Entity::Task(task), 2).unwrap();

        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(
            err.code,
            ExitCode::Transition,
            "a diverged freeze is code 6: {}",
            err.message
        );
        assert!(
            err.message.contains("changed since the claim"),
            "{}",
            err.message
        );
        assert!(
            !marker.exists(),
            "no verifier may run once the anchor diverges"
        );
        assert_eq!(t.task().status, TaskStatus::InProgress);
    }

    // -----------------------------------------------------------------------
    // Without verifiers: --proof
    // -----------------------------------------------------------------------

    #[test]
    fn without_verifiers_proof_is_mandatory_and_names_the_flag() {
        let t = Temp::new("");
        let id = t.seed(&[]);
        t.claim(&id, "claude-code@ank");

        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(err.code, ExitCode::Proof);
        assert!(err.message.contains("proof required"), "{}", err.message);
        assert!(err.hint.unwrap().contains("--proof"));
    }

    #[test]
    fn a_commit_proof_is_checked_and_an_assertion_is_taken_as_it_stands() {
        let t = Temp::new("");
        let id = t.seed(&[]);
        t.claim(&id, "claude-code@ank");
        let head = git::run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        // A commit that does not exist is refused: anyone with git can check
        // this one, so it is checked rather than trusted.
        let err = t
            .done(
                &["--proof", "commit:0000000000000000000000000000000000000000"],
                "claude-code@ank",
            )
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Proof, "{}", err.message);
        assert_eq!(t.task().status, TaskStatus::InProgress);

        t.done(&["--proof", &format!("commit:{head}")], "claude-code@ank")
            .unwrap();
        let task = t.task();
        assert_eq!(task.status, TaskStatus::Done);
        assert_eq!(task.proof.len(), 1);
        assert_eq!(task.proof[0].proof_type, ProofType::Commit);
        assert!(
            task.proof[0].verifier.is_none(),
            "nothing ran, so nothing is anchored"
        );
    }

    #[test]
    fn a_malformed_proof_is_named_precisely() {
        let t = Temp::new("");
        let id = t.seed(&[]);
        t.claim(&id, "claude-code@ank");
        for (arg, needle) in [
            ("no-colon-at-all", "expected <type>:<ref>"),
            ("nonsense:x", "unknown proof type"),
            ("assertion:", "carries no reference"),
        ] {
            let err = t.done(&["--proof", arg], "claude-code@ank").unwrap_err();
            assert_eq!(err.code, ExitCode::Proof, "{arg}: {}", err.message);
            assert!(err.message.contains(needle), "{arg}: {}", err.message);
            assert!(err.hint.is_some(), "{arg}");
        }
    }

    /// Through both verbs, on the same repository, in the same test.
    ///
    /// `attest` carried a copy of this grammar, and the failure mode was never
    /// the duplication itself -- it was the drift. Two verbs disagreeing about
    /// what a proof *is* would be a worse defect than the copy, and asserting
    /// the agreement by inspection is how it goes unnoticed. So the two are run
    /// against the same inputs and compared, which is a test that fails if
    /// anyone reintroduces a second parser.
    #[test]
    fn done_and_attest_refuse_a_malformed_proof_identically() {
        let t = Temp::new("");
        let id = t.seed(&[]);
        t.claim(&id, "claude-code@ank");

        let attest = |arg: &str| {
            let argv: Vec<String> = ["attest", &id.to_string(), "--proof", arg]
                .iter()
                .map(|a| a.to_string())
                .collect();
            let inv = crate::cli::parse(&argv).unwrap();
            let mut out = Vec::new();
            crate::human::attest(&inv, &t.repo(), "marie@laptop", &mut out).unwrap_err()
        };

        // Finished first, because `attest` applies to a done task and refusing
        // an unfinished one would answer before the proof is ever parsed.
        t.done(
            &["--proof", "assertion:reviewed by hand"],
            "claude-code@ank",
        )
        .unwrap();

        // The last one reaches the git check rather than the grammar: a commit
        // is verifiable by anyone with git, so both verbs check it rather than
        // trust it, and both have to say the same thing when it is not there.
        for arg in [
            "no-colon-at-all",
            "nonsense:x",
            "assertion:",
            "commit:",
            "commit:deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
        ] {
            let by_done = {
                // The task is finished now, so `done` refuses it before parsing.
                // A second repository, at the same point of the grammar.
                let u = Temp::new("");
                let i = u.seed(&[]);
                u.claim(&i, "claude-code@ank");
                u.done(&["--proof", arg], "claude-code@ank").unwrap_err()
            };
            let by_attest = attest(arg);

            assert_eq!(
                by_done.code, by_attest.code,
                "{arg}: done says {} and attest says {}",
                by_done.code, by_attest.code
            );
            assert_eq!(
                by_done.message, by_attest.message,
                "{arg}: the diagnosis is the grammar's, not the verb's"
            );

            // The hint is where the two are allowed to differ, and only there:
            // §4 makes it the exact command to run, and that command names the
            // verb. Strip each caller's own prefix and what remains must match.
            //
            // Not every hint carries one. A commit that is not in the
            // repository points at `git log`, which is the same next command
            // whoever asked -- so both strip to themselves and still agree.
            let done_hint = by_done.hint.expect("done names a next command");
            let attest_hint = by_attest.hint.expect("attest names a next command");
            assert_eq!(
                done_hint.trim_start_matches("ank done "),
                attest_hint.trim_start_matches(&format!("ank attest {id} ") as &str),
                "{arg}: the hints differ only by who is speaking\n  done:   {done_hint}\n  attest: {attest_hint}"
            );
            if done_hint.starts_with("ank ") {
                assert!(done_hint.starts_with("ank done "), "{arg}: {done_hint}");
                assert!(
                    attest_hint.starts_with(&format!("ank attest {id} ")),
                    "{arg}: {attest_hint}"
                );
            }
        }

        // And the missing-proof case, where the message names the purpose and
        // is therefore the one place the two are allowed to read differently.
        let missing = attest("");
        assert_eq!(missing.code, ExitCode::Proof);
    }

    // -----------------------------------------------------------------------
    // The ref, HEAD, and the log
    // -----------------------------------------------------------------------

    #[test]
    fn a_successful_done_turns_the_claim_into_a_completion_without_a_ttl() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one"]);
        t.claim(&id, "claude-code@ank");
        let head = git::run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        t.done(&[], "claude-code@ank").unwrap();

        match t.record().expect("the ref is transformed, never deleted") {
            Record::Completed(c) => {
                assert_eq!(c.commit, head);
                assert_eq!(c.branch.as_deref(), Some("main"));
                assert_eq!(c.identity, "claude-code@ank");
                assert!(!c.completed.is_empty());
            }
            other => panic!("expected a completion record, got {other:?}"),
        }
    }

    #[test]
    fn done_writes_one_log_entry_naming_its_proof() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one"]);
        t.claim(&id, "claude-code@ank");
        t.done(&[], "claude-code@ank").unwrap();

        let entries = t.log();
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].who, "claude-code@ank");
        assert!(
            entries[0].message.starts_with("done, proof "),
            "{:?}",
            entries[0]
        );
    }

    #[test]
    fn done_without_a_claim_is_refused_and_never_touches_another_agents_task() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one"]);

        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(err.code, ExitCode::Transition, "{}", err.message);
        assert!(
            err.message.contains("no task in progress"),
            "{}",
            err.message
        );

        // Held by somebody else: still not this agent's to finish.
        t.claim(&id, "codex@host-9");
        let err = t.done(&[], "claude-code@ank").unwrap_err();
        assert_eq!(err.code, ExitCode::Transition, "{}", err.message);
        assert_eq!(t.task().status, TaskStatus::InProgress);
    }

    #[test]
    fn an_explicit_id_must_match_head() {
        let t = Temp::new(PASSING);
        let id = t.seed(&["ok-one"]);
        t.claim(&id, "claude-code@ank");

        // A second task, not the one in progress.
        std::fs::copy(
            t.0.join(".ank/entities/TASK-000000000001.md"),
            t.0.join(".ank/entities/TASK-00000000ffff.md"),
        )
        .unwrap();
        let other = t.0.join(".ank/entities/TASK-00000000ffff.md");
        let text = std::fs::read_to_string(&other)
            .unwrap()
            .replace("TASK-000000000001", "TASK-00000000ffff");
        std::fs::write(&other, text).unwrap();

        let err = t
            .done(&["TASK-00000000ffff"], "claude-code@ank")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Transition, "{}", err.message);
        assert!(
            err.message.contains("not the task in progress"),
            "{}",
            err.message
        );

        // The redundant but matching form goes through.
        t.done(&["TASK-000000000001"], "claude-code@ank").unwrap();
        assert_eq!(t.task().status, TaskStatus::Done);
    }

    #[test]
    fn the_scope_hash_captures_the_files_and_not_the_commit() {
        let t = Temp::new("");
        std::fs::create_dir_all(t.0.join("src")).unwrap();
        std::fs::write(t.0.join("src/a.rs"), "fn a() {}").unwrap();
        let globs = vec!["src/**".to_string()];

        let first = scope_hash(&t.0, &globs).unwrap();
        assert!(first.starts_with("scope/"), "{first}");
        assert_eq!(scope_hash(&t.0, &globs).unwrap(), first, "stable");

        // The working tree changes with no commit: this is what a local proof
        // anchors, and the HEAD sha alone would not have moved.
        std::fs::write(t.0.join("src/a.rs"), "fn a() { todo!() }").unwrap();
        assert_ne!(scope_hash(&t.0, &globs).unwrap(), first);

        // A file outside the scope does not move it.
        let second = scope_hash(&t.0, &globs).unwrap();
        std::fs::write(t.0.join("elsewhere.txt"), "noise").unwrap();
        assert_eq!(scope_hash(&t.0, &globs).unwrap(), second);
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
        let t = Temp::new("");
        assert_unmaintained(&t.0);
    }
}
