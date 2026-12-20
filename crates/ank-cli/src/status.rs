//! The `status` verb: where am I, in one command (§4).
//!
//! It **composes and introduces no state of its own**. The branch comes from
//! git, the claim from `refs/ank/claims/*`, the identity and its source from the
//! single resolution `startup` performs for every verb, the perimeter's
//! constraints from the same matching `context` binds with, and the queue, the
//! unmerged completions and the findings all come out of the one `inspect` pass
//! `check` and `review` already share. Anything computed a second way here would be a second answer
//! able to disagree with the first, which is the defect this session spent three
//! tasks removing.
//!
//! **A reader never fails for want of something to say.** No claim, no remote,
//! no default branch, no commit at all: each is a line, not an error. `status`
//! is what an agent runs when it does not know where it is, and that is exactly
//! the situation in which a refusal is least useful.

use crate::cli::{Invocation, Result};
use crate::config::Config;
use crate::context;
use crate::git;
use crate::human;
use crate::index::{Index, Row, Verdict};
use crate::json::Obj;
use crate::repo::Repo;
use ank_contract::ExitCode;
use ank_core::EntityKind;
use std::io::Write;

pub fn run(
    inv: &Invocation,
    repo: &Repo,
    cfg: &Config,
    identity: &str,
    identity_source: crate::identity::Source,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    // git per verb, never at startup (ADR-9307e5d214a7). Outside a repository
    // `status` still answers on the corpus, and the coordination plane becomes
    // the one thing it says it cannot see. Both are three-state on purpose:
    // `None` is the question never asked, and it is not the same answer as a
    // repository with no commit yet, or one whose default branch is
    // indeterminable. Collapsing them would print "unborn, no commit yet" at a
    // caller who has no repository at all.
    let coordinated = git::usable_here(&repo.corpus);
    let branch = if coordinated {
        Some(git::current_branch(&repo.corpus)?)
    } else {
        None
    };
    let default = if coordinated {
        Some(git::resolve_default_branch(
            cfg.default_branch.as_deref(),
            git::origin_head(&repo.corpus)?.as_deref(),
        ))
    } else {
        None
    };

    // **What origin fetches, asked once and repaired when it lacks the
    // refspec** (TASK-623d80886c2f, ADR-1b030fe70442). Asked here, before the
    // plane below is read, because the repair fetches `refs/ank/*` and the
    // plane has to see what it brought. It is also a line of its own further
    // down, a finding `check` counts, and part of the key the cached verdict
    // hangs on: `.git/config` is in no file the index digests. One `git
    // config` process in a clone that has the refspec, handed to the
    // inspection rather than asked a second time (ADR-cc65f1388a71).
    //
    // The same process says whether a remote named `ank` carries the claims
    // (ADR-b6fe84504ff2), which `status` names on every call: its pattern
    // names `remote.ank.url` beside origin's keys rather than a second
    // `git config` asking it.
    let remotes = coordinated.then(|| {
        let (remotes, repaired) = crate::init::repair_remotes(&repo.corpus);
        if let Some(line) = repaired.filter(|_| !inv.quiet()) {
            eprintln!("{line}");
        }
        remotes
    });
    let origin = remotes.map(|r| r.origin);
    let coordination = remotes.filter(|r| r.ank).map(|_| git::COORDINATION);
    // Where everything but the claims goes once `ank` takes them: origin, or
    // nowhere at all, as at level 0.
    let rest = match origin {
        Some(crate::init::OriginFetch::NoOrigin) | None => "stays local",
        Some(_) => "stays on origin",
    };

    // **The rows of the answer, and not every hot row** (TASK-46cab6290288):
    // the held task, the titles of what is held elsewhere, the ADRs a held
    // perimeter is judged against, and a count where a count is printed.
    let mut index = Index::open(&repo.ank)?;

    // **Every live claim in the repository, the caller's and everybody
    // else's** (§5, TASK-dacbcae6134c). `context` in execution mode shows none
    // of it and is right not to: it exists to remove choice, and a list of what
    // other agents hold is choice-shaped. The information is not withheld, it
    // is relocated here — `status` is off the loop, costs nothing to skip, and
    // is the verb an agent runs to learn where things stand rather than what to
    // do next.
    //
    // Read through the same plane every listing verb uses, not a second
    // enumeration of the refs: one plane, one reading, and a second one would
    // be free to disagree with the first.
    //
    // Claims and the mirror, asked together and before `claim::on_task` below asks
    // for claims alone: the widest request is the first one, so the plane is
    // one batch (TASK-dd3ab6cb2dcc).
    let plane = context::plane(
        &repo.corpus,
        git::Namespaces::CLAIMS | git::Namespaces::MIRROR_CLAIMS,
        &mut Vec::new(),
    )?;

    // The claim decides the perimeter, exactly as it decides `context`'s mode
    // (§5): holding one, an agent's question is about its own task. The title
    // and scope come from the index rather than the store, because `status` has
    // already read the index and a second read is a second chance to disagree.
    //
    // A lapsed claim is reported as one, not as absent and not as live. It is
    // still this agent's task — `log` and `done` retake it (§3) — so saying
    // "no claim" would be false; and the expiry alone is a past timestamp a
    // reader scans over, so the state is spelled out in words. Nothing here is
    // carried by a date the reader has to compare against the clock.
    let standing = if coordinated {
        crate::claim::on_task(&repo.corpus, identity)?
    } else {
        None
    };
    let held = standing
        .as_ref()
        .map(|s| (s.id.clone(), s.object.clone(), s.record.clone()));
    let lapsed = standing.as_ref().is_some_and(|s| s.lapsed);
    let expiry = |raw: &str| -> String {
        if lapsed {
            format!("{raw} (lapsed; the next log or done retakes it)")
        } else {
            raw.to_string()
        }
    };
    let held_row = match &held {
        Some((id, _, _)) => index.get(id)?,
        None => None,
    };
    let claimed: Option<(&Row, String, String)> = held.as_ref().and_then(|(_, _, record)| {
        held_row
            .as_ref()
            .map(|r| (r, record.expires.clone(), record.claimed.clone()))
    });

    // **Every live claim of this identity, not only the one binding the
    // perimeter** (TASK-38b384543551). `claim` names a second one at the moment
    // it is taken and never again, and a convention that announces itself only
    // when it is taken fades exactly as a session lengthens. `status` is the
    // verb a session runs when it has lost track, so it is the second occasion
    // the tool never had — two sessions in one tree, both with ANK_AGENT unset,
    // read as one agent, and the misread that followed cost a release taken for
    // no reason on 2026-08-08.
    //
    // Still a warning and never a refusal: one claim at a time is a convention,
    // parallel agents with distinct identities are the design (§7), and the
    // case worth naming is the one where they are not.
    let also_held = match &standing {
        Some(s) => {
            crate::claim::live_claims_of(&repo.corpus, identity, &s.id, crate::claim::now_secs())?
        }
        None => Vec::new(),
    };

    // **The namespace enumerated once in this module**, for the two questions
    // that need the objects rather than the records: the drift against origin
    // below, and the key the corpus verdict hangs on (ADR-f3d1dea65d84). It used
    // to be asked inside the `--remote` arm alone, which is why it moves rather
    // than multiplies.
    //
    // `None` is the failure and not the empty namespace: a repository with no
    // `refs/ank/*` answers with an empty list, and a `for-each-ref` that would
    // not run answers with nothing at all. The verdict below reads that
    // difference — a key it cannot establish is a full price it pays.
    let here_refs = if coordinated {
        git::ank_refs(&repo.corpus).ok()
    } else {
        Some(Vec::new())
    };

    let mut elsewhere: Vec<Held> = plane
        .claims
        .iter()
        .filter_map(|(id, state)| match state {
            // **The title, joined below in one query for every line.** Without
            // it the reader holds an id and has to run `show` once per claim
            // to learn what anybody is doing, which is the question the
            // section exists to answer.
            context::Coordination::Claimed {
                holder,
                claimed,
                expires,
            } if holder != identity => Some(Held {
                id: id.clone(),
                title: None,
                holder: Some(holder.clone()),
                claimed: Some(claimed.clone()),
                expires: Some(expires.clone()),
                seen: None,
                peer: None,
            }),
            _ => None,
        })
        .collect();

    // **What a watcher mirrored, which is the same fact arriving without the
    // round trip** (ADR-4b45f344344f). `refs/ank/claims/*` in this clone is
    // whatever somebody last fetched by hand, so on a parc of clones the
    // section above reports holders as of an hour ago and has no way to say so.
    // A watcher mirrors the remote's claims on the interval its declaration
    // states, and reading that mirror is what makes this line current.
    //
    // **Added, never substituted.** A local record wins where both carry the
    // same task: the mirror is news about other clones and the local plane is
    // this one's own arbitration, and a background process may not overrule it.
    // Where no watcher runs the map is empty and every line below is exactly
    // what it was -- which is the whole of "nothing depends on it", asserted
    // rather than promised.
    //
    // `seen` stays untouched: it answers whether `--remote` found the ref on
    // origin, which is a different question from where this clone read the
    // record. A mirrored claim carries a holder and an expiry like any other,
    // because the record itself is here to be read.
    for (id, state) in &plane.mirrored {
        let context::Coordination::Claimed {
            holder,
            claimed,
            expires,
        } = state
        else {
            continue;
        };
        if holder == identity || plane.claims.contains_key(id) {
            continue;
        }
        elsewhere.push(Held {
            id: id.clone(),
            title: None,
            holder: Some(holder.clone()),
            claimed: Some(claimed.clone()),
            expires: Some(expires.clone()),
            seen: None,
            peer: None,
        });
    }

    // **The remote plane, only when it is asked for** (§7, ADR-47e2ac102f58).
    // The default stays what §7 says it is: `claim` is the one verb that pays
    // for the network, and every other verb describes the plane it has. What is
    // added is an opt-in, because on a parc of clones the local plane is not a
    // smaller truth, it is a different one — and a status that cannot say so is
    // misleading exactly when several agents are running.
    //
    // Read with `ls-remote` and never fetched: writing refs into this clone as
    // a side effect of a question would be a reader sanitising the plane
    // underneath everybody else, which is the rule the whole module already
    // follows with `prune: false`.
    let remote = if inv.has("--remote") {
        remote_refs(&repo.corpus, coordinated, remotes)
    } else {
        Remote::NotAsked
    };

    // **The refs drift, out of the namespace the call above already read.**
    // `ls-remote` was widened from `refs/ank/claims/*` to `refs/ank/*` rather
    // than called a second time, so this costs no round trip `status` was not
    // already making -- and it is asked only under `--remote`, because without
    // the flag `status` makes no network call at all and a verb read this often
    // does not start.
    //
    // The local half is `for-each-ref`, which is local, and which `plane` and
    // `inspect` already run: nothing here reaches past the repository.
    let refs_drift = match &remote {
        Remote::Read(there) => here_refs
            .as_ref()
            .map(|here| RefDrift::measure(here, there)),
        _ => None,
    };

    let remote_ids = remote.claims();
    if let Remote::Read(_) = &remote {
        let ids = &remote_ids;
        for held in &mut elsewhere {
            held.seen = Some(if ids.contains(&held.id) {
                Seen::Both
            } else {
                Seen::Here
            });
        }
        // A ref origin holds that this clone has never seen. Its record is not
        // here to be read, so the id and the title the corpus already carries
        // are the whole of what can honestly be said — never a holder, and
        // never that it is a claim rather than the completion record that
        // shares the namespace.
        for id in ids {
            // Both sources, because a claim already listed is a claim already
            // listed however it got here: from this clone's own plane, or from
            // a mirror a watcher filled.
            if plane.claims.contains_key(id) || elsewhere.iter().any(|h| &h.id == id) {
                continue;
            }
            elsewhere.push(Held {
                id: id.clone(),
                title: None,
                holder: None,
                claimed: None,
                expires: None,
                seen: Some(Seen::Origin),
                peer: None,
            });
        }
    }
    // By id, as `live_claims_of` orders its own answer: the plane is a map, and
    // a status whose lines move between two runs that changed nothing is a
    // status nobody diffs. The two planes sort into one list rather than into
    // two sections, so the id stays the thing a reader scans.
    //
    // **Each declared peer's claims, under `--peers`** (ADR-67f7abf3657e), after
    // this corpus's: one `for-each-ref` and one batch over the peer's own
    // `refs/ank/*`, read and never written, and a title loaded for each claimed
    // task alone rather than the peer's corpus parsed to name a few. Shown and
    // never arbitrated: claims stay per repository (ADR-ed3e14d0f991), so a
    // claim this identity holds over there is listed like anybody's.
    // The titles of every line of this corpus, in one query that reads their
    // rows and no other.
    let mut wanted: Vec<ank_core::EntityId> = elsewhere.iter().map(|h| h.id.clone()).collect();
    wanted.sort_by_key(|id| id.to_string());
    wanted.dedup();
    let titled = index.rows_of(&wanted)?;
    for held in &mut elsewhere {
        held.title = titled
            .iter()
            .find(|r| r.id == held.id)
            .map(|r| r.title.clone());
    }
    let peered = inv.has("--peers").then(|| crate::repo::peers_of(repo, cfg));
    if let Some((peers, warnings)) = &peered {
        if !inv.quiet() {
            for w in warnings {
                crate::cli::warn(crate::style::PLAIN, &w.to_string(), &[], None);
            }
        }
        for peer in peers {
            let claims =
                context::coordination(&peer.repo.corpus, &mut Vec::new()).unwrap_or_default();
            let store = crate::store::Store::new(&peer.repo.ank);
            for (id, state) in claims {
                let context::Coordination::Claimed {
                    holder,
                    claimed,
                    expires,
                } = state
                else {
                    continue;
                };
                elsewhere.push(Held {
                    title: store.load(&id).ok().map(|l| l.entity.title().to_string()),
                    id,
                    holder: Some(holder),
                    claimed: Some(claimed),
                    expires: Some(expires),
                    seen: None,
                    peer: Some(peer.name.clone()),
                });
            }
        }
    }
    // This corpus first, then each peer by name: the peer is `None` on every
    // row without `--peers`, so the order there is the id's as it always was.
    elsewhere.sort_by(|a, b| (&a.peer, a.id.to_string()).cmp(&(&b.peer, b.id.to_string())));
    let only_on_origin = elsewhere
        .iter()
        .filter(|h| h.seen == Some(Seen::Origin))
        .count();

    // The default branch, once, for the key below and for the fields further
    // down. `Some(Err(_))` is a branch that could not be resolved, which is a
    // state and not an absence — the two collapse here because neither names a
    // commit to compare a corpus against.
    let default_branch = default.as_ref().and_then(|d| d.as_ref().ok()).cloned();

    // **The corpus verdict, and where it comes from is the whole of what
    // changed here** (ADR-f3d1dea65d84). It used to be `human::inspect`
    // unconditionally: a walk of both storage layouts and a parse of every
    // entity file, run so that two integers could be printed. `check` pays that
    // because reading the corpus is its answer; `status` gives a summary, and a
    // summary is not a re-derivation.
    //
    // Nothing the verb *says* moved to buy it. The numbers are the same numbers
    // under the same keys with the same types, and on a key that does not match
    // they are computed by the same single pass they always were.
    let verdict = corpus_verdict(
        repo,
        cfg,
        &mut index,
        &plane,
        default_branch.as_deref(),
        here_refs.as_deref(),
        remotes,
    )?;
    let drift = verdict.drift_branch.as_ref().map(|branch| human::Drift {
        branch: branch.clone(),
        entities: verdict.drift_entities,
    });

    let constraints = match &claimed {
        // Under a claim the perimeter is the task's own scope, and a scope is a
        // set of globs rather than a path — so the question is whether the two
        // sets can meet, asked at the directory each glob is anchored at.
        Some((task, _, _)) => index
            .by_status(EntityKind::Adr, "accepted")?
            .iter()
            .filter(|r| {
                task.scope
                    .iter()
                    .any(|g| context::in_perimeter(&r.scope, Some(&anchor_of(g))))
            })
            .count(),
        None => index.count(&[EntityKind::Adr], "accepted")?,
    };
    // The peer ADRs that bind this perimeter, under `--peers`: the resolution
    // `context` serves them by, over the peers already opened above, so each is
    // opened once and an unreadable one warned about once (ADR-67f7abf3657e).
    let constraints = constraints
        + peered.as_ref().map_or(0, |(peers, _)| {
            context::peer_adrs_in(repo, peers, None, &mut Vec::new())
                .iter()
                .filter(|p| p.adr.status.as_str() == "accepted")
                .filter(|p| match &claimed {
                    Some((task, _, _)) => task
                        .scope
                        .iter()
                        .any(|g| context::in_perimeter(&p.globs, Some(&anchor_of(g)))),
                    None => true,
                })
                .count()
        });

    // Both kinds `accept` promotes, for the reason `review` states at the loop
    // that builds the same queue (TASK-73e81a8a804d): a proposed spec is
    // waiting for the same signature, and a count that omitted it reported an
    // empty queue over a document sitting in one. The constraints line above
    // stays ADR-only, because it counts what binds this perimeter and a spec
    // declares no constraint.
    let queue = index.count(&[EntityKind::Adr, EntityKind::Spec], "proposed")?;

    // Finished on a branch the default has not caught up with. `inspect` has
    // already decided this; reading its findings keeps one answer rather than
    // two, and it is silent by construction when the default branch is
    // unknown — which is what the warning below exists to say out loud.
    let unmerged = verdict.unmerged;

    if inv.json() {
        // `lapsed` rather than a date the caller has to compare against its own
        // clock: the human surface says it in words, and a rendering that knows
        // something the other two do not is the defect, not the economy.
        let claim_json = match &claimed {
            Some((task, expires, claimed)) => Obj::new()
                .str("id", &task.id.to_string())
                .str("expires", expires)
                .bool("lapsed", lapsed)
                .str("claimed", claimed)
                .finish(),
            None => "null".into(),
        };
        // The same information, not a shorter version of it: a caller that
        // scripts around `status` is exactly the caller running several
        // sessions, and a field the human surface has and this one lacks would
        // hide the case from the reader most likely to cause it.
        let also_json: Vec<String> = also_held
            .iter()
            .map(|(id, c)| {
                Obj::new()
                    .str("id", &id.to_string())
                    .str("expires", &c.expires)
                    .str("claimed", &c.claimed)
                    .finish()
            })
            .collect();
        // The other agents' claims, on the same terms as `also_held`: a caller
        // that scripts around `status` is the one most likely to be running
        // several agents at once, and a field the human surface has and this
        // one lacks hides the case from the reader most likely to meet it.
        //
        // `title` beside the three fields that were already here, and `seen`
        // beside them all. `holder` and `expires` are null for a claim seen on
        // origin alone — the record is not in this clone, and a JSON surface
        // that guessed them would be the one rendering that knows something the
        // other two do not. `seen` is null when the remote was not consulted,
        // which is not the same answer as "here only".
        let elsewhere_json: Vec<String> = elsewhere
            .iter()
            .map(|h| {
                let row = Obj::new()
                    .str("id", &h.id.to_string())
                    .opt_str("title", h.title.as_deref())
                    .opt_str("holder", h.holder.as_deref())
                    .opt_str("expires", h.expires.as_deref())
                    .opt_str("seen", h.seen.map(Seen::word))
                    .opt_str("claimed", h.claimed.as_deref());
                if peered.is_some() {
                    row.opt_str("peer", h.peer.as_deref()).finish()
                } else {
                    row.finish()
                }
            })
            .collect();
        // Value and source as separate fields, which is the shape `config`
        // already gives an answer whose provenance is half of it: a script
        // matching on the token decides, and never on the parenthesis the
        // human surface writes.
        let identity_json = Obj::new()
            .str("value", identity)
            .str("source", identity_source.word())
            .finish();
        // Null is the question never answered, and it is not zero: a caller
        // that reads zero has been told the corpus is level, which is exactly
        // the answer no verb may give without having compared (§4).
        let drift_json = match &drift {
            Some(d) => Obj::new()
                .str("branch", &d.branch)
                .num("entities", d.entities)
                .finish(),
            None => "null".into(),
        };
        // The corpus this answer is about, keyed on something a reader can hold
        // (ADR-621a7fd96ce1). A board showing three repositories has to key its
        // rows on something, and until now the only thing it had was the path --
        // which two worktrees of one repository disagree about and two clones on
        // two machines can share. `null` for a tree with no history, which is
        // the one corpus that cannot be named and says so.
        let corpus = crate::repo::identity(&repo.corpus);
        // Null is the question never asked, and it is not "level": a caller
        // reading zeroes has been told this checkout's refs match origin's,
        // which is exactly the answer no verb may give without having compared.
        // Without `--remote` nothing was compared, so there is nothing to say.
        let refs_json = match &refs_drift {
            Some(d) => Obj::new()
                .num("stale", d.stale)
                .num("absent", d.absent)
                .finish(),
            None => "null".into(),
        };
        let doc = Obj::document()
            .opt_str("corpus", corpus.as_deref())
            // Both collapse to null, and legitimately: a parser asking for the
            // branch gets "there is none to report", and the three ways of
            // having none are a distinction the human surface draws in words.
            .opt_str("branch", branch.as_ref().and_then(|b| b.as_deref()))
            .opt_str(
                "default_branch",
                default
                    .as_ref()
                    .and_then(|d| d.as_ref().ok())
                    .map(|s| s.as_str()),
            )
            .raw("identity", &identity_json)
            .raw("claim", &claim_json)
            .raw("drift", &drift_json)
            .array("also_held", also_json)
            // Whether origin was read, and nothing else: a caller that asked
            // for the remote plane and got the local one has to be able to tell,
            // and `--json` has nowhere to put the warning the human surface
            // prints. False is both "not asked" and "asked, no remote to read",
            // which `seen` then separates — null everywhere, or a word.
            .bool("remote", matches!(remote, Remote::Read(_)))
            // The remote claims travel on when it is not origin, and null
            // when it is: a remote called `ank` for another reason is seen
            // at once (ADR-b6fe84504ff2).
            .opt_str("coordination_remote", coordination)
            .raw("refs", &refs_json)
            .array("elsewhere", elsewhere_json)
            .num("constraints", constraints)
            .num("queue", queue)
            .num("unmerged", unmerged)
            .num("faults", verdict.faults)
            .num("signals", verdict.signals)
            // Of those, the ones owing nothing (ADR-61c273118d97).
            .num("unowed", verdict.unowed)
            .finish();
        let _ = writeln!(out, "{doc}");
        return Ok(ExitCode::Ok);
    }
    if inv.quiet() {
        return Ok(ExitCode::Ok);
    }

    // The keys recede and the values do not (§4). `status` is the one output
    // whose lines are label-and-value rather than sentences, so the label is
    // what a reader skips once they know the shape.
    let style = inv.style();
    match (&branch, &default) {
        (Some(Some(b)), Some(Ok(d))) => {
            let _ = writeln!(out, "{} {b} (default {d})", style.key("branch"));
        }
        (Some(Some(b)), _) => {
            let _ = writeln!(out, "{} {b}", style.key("branch"));
            // Degraded, and named. Without a default branch nothing can say
            // whether a completion ref has landed, and a silent zero above
            // would read as "nothing is pending".
            let _ = writeln!(
                out,
                "{} no default branch, so completion refs are neither pruned nor \
                 judged (ank config default_branch <name>)",
                inv.style().yellow("warning:")
            );
        }
        // A repository with no commit is the nominal state of one freshly
        // `ank init`-ed, not an error.
        (Some(None), _) => {
            let _ = writeln!(out, "{} unborn, no commit yet", style.key("branch"));
        }
        // No repository at all, which is a corpus being read rather than
        // coordinated (ADR-9307e5d214a7). Said as a state and not as a warning:
        // nothing here is wrong, and the lines below that describe claims are
        // about a plane that does not exist rather than one that is empty.
        (None, _) => {
            let _ = writeln!(
                out,
                "{} none, no git repository here (git init to coordinate)",
                style.key("branch")
            );
        }
    }

    // Immediately under the branch lines, because it is the branch pair it
    // qualifies (§4, ADR-47e2ac102f58): the two names above say where this
    // checkout is, and this says whether the corpus under them is the one
    // everybody else reads.
    //
    // Out of `inspect` and not computed here, on the rule this module opens
    // with: `check` renders the same count from the same pass, and a second
    // computation would be a second answer able to disagree.
    //
    // **Printed when there is no drift as well.** A reader who has to tell
    // "level" from "never asked" by the absence of a line is reading silence,
    // and the absence is what the unaskable cases already mean here.
    if let Some(drift) = &drift {
        let line = match drift.entities {
            0 => format!("none, level with {}", drift.branch),
            n => format!(
                "{n} entity file(s) differ from {} (git merge {})",
                drift.branch, drift.branch
            ),
        };
        let _ = writeln!(out, "{} {line}", style.key("drift"));
    }

    // Beside the branch drift and immediately under it, because it is the same
    // question asked of the other plane: the line above says how far this
    // checkout's entity files are from the default branch, and this says how
    // far its `refs/ank/*` are from origin's (ADR-47e2ac102f58 gives `status`
    // the naming of drift).
    //
    // **A signal, and never a wall.** Nothing is refused, nothing is rewritten,
    // no exit code moves. ADR-6b3f19e08a24 keeps immutability verifiable by
    // hash and never defended by the CLI, and ADR-3877fef1d662 states the same
    // of the actor convention: what a signal buys is that the ordinary case
    // becomes legible, not that the dishonest case becomes impossible.
    if let Some(drift) = &refs_drift {
        let _ = writeln!(out, "{} {}", style.key("refs"), drift.line());
    }

    // Where claims travel, said only when it is not origin: a repository with
    // a remote named `ank` arbitrates its claims there and keeps everything
    // else on origin (ADR-b6fe84504ff2), and a remote given that name for
    // another reason has to be visible the first time anybody looks.
    if let Some(name) = coordination {
        let _ = writeln!(
            out,
            "{} {name} carries refs/ank/claims/*, everything else {rest}",
            style.key("coordination")
        );
    }

    // The fetch side of the same plane, and asked with no network: whether a
    // plain `git fetch` would bring `refs/ank/*` at all. Said only when it
    // would not, because the ordinary answer is that it does, and no origin is
    // level 0 and nominal (§7). The sentence is `check`'s, from the one place
    // both read it.
    if origin == Some(crate::init::OriginFetch::Lacks) {
        let _ = writeln!(
            out,
            "{} {}",
            style.yellow("warning:"),
            human::origin_refspec_gap()
        );
    }
    for (_, gap) in remotes.map(human::claims_refspec_gaps).unwrap_or_default() {
        let _ = writeln!(out, "{} {gap}", style.yellow("warning:"));
    }

    // Immediately above the claim, because it is the claim lines it explains.
    // An identity that fell back is the one fact nothing else on this path
    // names: `log` and `done` from the wrong one are refused on state — the
    // claim is held by somebody else — and that message talks about claims,
    // correctly, while the reader's actual mistake was one line higher.
    //
    // Plain text, source included, both ways round (ADR-1f70ce2c3eac). The
    // source is not decoration on the value: `claude-code/6f4f` names a
    // session and `seanl@sean-laptop` names a machine, so two sessions in one
    // checkout that both let it fall back are one agent to every ref the tool
    // writes.
    let _ = writeln!(
        out,
        "{} {identity} {}",
        style.key("identity"),
        identity_source.display()
    );

    match &claimed {
        Some((task, expires, _)) => {
            let _ = writeln!(
                out,
                "{} {} {}",
                style.key("claim"),
                style.id(&task.id.to_string()),
                task.title
            );
            let _ = writeln!(out, "  {} {}", style.key("expires"), expiry(expires));
            also_claimed(out, &also_held, &style);
        }
        // A held claim whose task the index has lost would print nothing at
        // all, so the ref is reported on its own rather than dropped.
        None => match &held {
            Some((id, _, record)) => {
                let _ = writeln!(
                    out,
                    "{} {} (no such task in the corpus)",
                    style.key("claim"),
                    style.id(&id.to_string())
                );
                let _ = writeln!(
                    out,
                    "  {} {}",
                    style.key("expires"),
                    expiry(&record.expires)
                );
                also_claimed(out, &also_held, &style);
            }
            None => {
                let _ = writeln!(out, "{}", style.key("no claim"));
            }
        },
    }

    // Immediately above the claims it qualifies, and said once: a flag that
    // could not do what it was asked has to say so before the lines it was
    // meant to change, or the reader takes the local plane for the answer they
    // asked for. Degraded and never refused — a reader does not fail for want
    // of a remote (§2).
    if let Remote::Missing(why) = &remote {
        let _ = writeln!(out, "{} {why}", style.yellow("warning:"));
    }

    // Said even when there is nothing to say. Silence and "this verb does not
    // answer that" read identically, and the whole point of relocating the
    // question here is that it has an answer (§5).
    match elsewhere.len() {
        0 => {
            let _ = writeln!(out, "{}", style.key("elsewhere no claim by another agent"));
        }
        n => {
            let counted = match only_on_origin {
                0 => format!("{n} claim(s) by other agents"),
                m => format!("{n} claim(s) by other agents, {m} on origin only"),
            };
            let _ = writeln!(out, "{} {counted}", style.key("elsewhere"));
            for held in &elsewhere {
                // A claim whose task the index has lost is reported on its own
                // terms rather than dropped, exactly as a held one is above: a
                // ref naming a task this checkout does not carry is a branch
                // that has not arrived, and it is a fact about the plane.
                let what = match &held.title {
                    Some(title) => format!("{title} ({})", held.state()),
                    None => format!("({}, no such task in the corpus)", held.state()),
                };
                let id = match &held.peer {
                    Some(peer) => format!("{}@{peer}", held.id),
                    None => held.id.to_string(),
                };
                let _ = writeln!(out, "  {} {what}", style.id(&id));
            }
            // Once under the section rather than on every line, exactly as the
            // way out of a shared identity is: what it names is the command
            // that turns those lines into readable records, and repeating it is
            // repeating a fix, not a fact.
            if only_on_origin > 0 {
                let _ = writeln!(
                    out,
                    "  a claim on origin only is a ref this clone has never seen \
                     (git fetch origin \"+refs/ank/*:refs/ank/*\")"
                );
            }
        }
    }

    let perimeter = match &claimed {
        Some((task, _, _)) => format!("the scope of {}", task.id),
        None => "the whole repository".to_string(),
    };
    let _ = writeln!(
        out,
        "{} {perimeter}, {constraints} constraint(s)",
        style.key("perimeter")
    );
    let _ = writeln!(
        out,
        "{} {queue} proposal(s), {unmerged} finished elsewhere",
        style.key("queue")
    );
    let _ = writeln!(
        out,
        "{} {} fault(s), {} signal(s), {} owing nothing",
        style.key("corpus"),
        if verdict.faults == 0 {
            verdict.faults.to_string()
        } else {
            style.red(&verdict.faults.to_string())
        },
        verdict.signals - verdict.unowed,
        verdict.unowed
    );

    // Ends with the command to run next (§4), chosen by the state just printed
    // rather than fixed: a last line that never changes is one nobody reads.
    let next = if verdict.faults > 0 {
        "ank check"
    } else if claimed.is_some() || held.is_some() {
        "ank done"
    } else {
        "ank context"
    };
    let _ = writeln!(out, "\n{}", style.next(&format!("> {next}")));
    Ok(ExitCode::Ok)
}

/// The mechanical verdict, from the index if the index can prove it still holds,
/// and from the one `inspect` pass otherwise (ADR-f3d1dea65d84).
///
/// **A cache whose key is wrong makes the verb lie, and a lying `status` is
/// worse than a slow one.** So the key is every input the verdict is a function
/// of, and a key that cannot be established is not a key: the verb pays the full
/// price rather than guessing, which is the one behaviour that is never wrong.
fn corpus_verdict(
    repo: &Repo,
    cfg: &Config,
    index: &mut Index,
    plane: &context::Plane,
    default_branch: Option<&str>,
    refs: Option<&[git::AnkRef]>,
    remotes: Option<crate::init::Remotes>,
) -> Result<Verdict> {
    let key = verdict_key(repo, index, plane, default_branch, refs, remotes)?;
    if let Some(key) = &key {
        if let Some(hit) = index.verdict(key) {
            return Ok(hit);
        }
    }
    // `prune: false`. A reader does not sanitise the coordination plane
    // underneath everyone else, which is the rule `context` already follows.
    let report = human::inspect_with(repo, cfg, None, false, remotes, Some(&mut *index))?;
    let halves = report.clone().halves();
    let verdict = Verdict {
        faults: report.faults(),
        // A folded kind is one signal, as `check` prints it (ADR-df1035934387),
        // folded within its half (ADR-61c273118d97).
        signals: halves.signals(),
        unowed: halves.unowed(),
        unmerged: report
            .findings
            .iter()
            .filter(|f| f.message.contains("has not caught up"))
            .count(),
        drift_branch: report.drift.as_ref().map(|d| d.branch.clone()),
        drift_entities: report.drift.as_ref().map_or(0, |d| d.entities),
    };
    if let Some(key) = &key {
        index.remember_verdict(key, &verdict);
    }
    Ok(verdict)
}

/// Everything the verdict is a function of, in one hash — or `None`, meaning
/// there is no key and the answer has to be computed.
///
/// Both halves ADR-f3d1dea65d84 names are here and neither is sufficient: the
/// file state, because the check reads the corpus, and `refs/ank/*`, because it
/// reads orphaned claims that live in the refs and in no file at all.
///
/// **The refs are in it twice, as objects and as what the clock makes of
/// them.** A claim lapses with nothing on disk moving: the ref is the same ref,
/// the record is the same record, and the check reports a signal it did not
/// report a minute earlier. The plane has already read that — with
/// `claim::is_expired`, the same predicate the check itself uses — so the
/// reading is taken from there rather than dated a second time here, where a
/// tolerance restated could drift from the one that owns it.
///
/// The rest are the inputs that would otherwise be silent: the default branch,
/// which the drift and the completion refs are judged against; `config.yml`,
/// which declares the verifiers and the budget the findings are measured with;
/// `allowed_signers`, which decides whether a ratification is checkable; what
/// origin fetches, which lives in `.git/config`; and the build, because the checks are its and an upgrade asks a different question
/// rather than reusing the old answer.
fn verdict_key(
    repo: &Repo,
    index: &Index,
    plane: &context::Plane,
    default_branch: Option<&str>,
    refs: Option<&[git::AnkRef]>,
    remotes: Option<crate::init::Remotes>,
) -> Result<Option<String>> {
    // `for-each-ref` would not run, so half the key is unknown. Nothing is read
    // from the cache and nothing is written to it.
    let Some(refs) = refs else {
        return Ok(None);
    };
    // **The one finding the key cannot express**, and the corpus that carries it
    // is therefore never memoised. An entity dated in the future is reported as
    // such until a day before its own timestamp, so the verdict turns over on
    // the clock with no state behind it to hash — and a threshold restated here
    // would be a second copy of a rule that lives in the check. A corpus in this
    // condition is already anomalous and `check` says so; what it costs is the
    // full price, which is exactly what a verb with no key owes.
    if index.any_created_after(crate::claim::now_secs())? {
        return Ok(None);
    }
    let mut material = format!("ank {}\n", env!("CARGO_PKG_VERSION"));
    material.push_str(&format!("files {}\n", index.files_digest()?));
    // Sorted, because `for-each-ref` orders its own answer and a key that
    // depended on that would be a key nobody could reason about.
    let mut named: Vec<(&str, &str)> = refs
        .iter()
        .map(|r| (r.name.as_str(), r.object.as_str()))
        .collect();
    named.sort_unstable();
    for (name, object) in named {
        material.push_str(&format!("ref {name} {object}\n"));
    }
    let mut read: Vec<(String, &'static str)> = plane
        .claims
        .iter()
        .map(|(id, state)| {
            let word = match state {
                context::Coordination::Free => "free",
                context::Coordination::Claimed { .. } => "claimed",
                context::Coordination::Lapsed { .. } => "lapsed",
                context::Coordination::Finished { .. } => "finished",
            };
            (id.to_string(), word)
        })
        .collect();
    read.sort_unstable();
    for (id, word) in read {
        material.push_str(&format!("claim {id} {word}\n"));
    }
    match default_branch {
        Some(branch) => {
            let tip = match git::output(
                &repo.corpus,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{branch}^{{commit}}"),
                ],
            ) {
                // A branch that names no commit is a state and not a failure —
                // the nominal shape of a freshly initialised repository — and it
                // becomes a different key the moment a commit arrives.
                Ok(out) if !out.status.success() => String::new(),
                Ok(out) => String::from_utf8_lossy(&out.stdout).trim().to_string(),
                // git would not run at all: no key.
                Err(_) => return Ok(None),
            };
            material.push_str(&format!("default {branch} {tip}\n"));
        }
        None => material.push_str("default none\n"),
    }
    // What origin and `ank` fetch, because `check` reports a refspec either
    // lacks and `.git/config` is in no file digested above.
    material.push_str(&format!("remotes {remotes:?}\n"));
    // Absent and empty are the same key on purpose: both are a corpus that
    // declares nothing, which is what the readers of these two files already
    // make of them.
    for name in ["config.yml", "allowed_signers"] {
        let bytes = std::fs::read(repo.ank.join(name)).unwrap_or_default();
        material.push_str(&format!("{name} {}\n", crate::index::hash_bytes(&bytes)));
    }
    Ok(Some(crate::index::hash_bytes(material.as_bytes())))
}

/// The other live claims this identity holds, under the one binding the
/// perimeter.
///
/// Indented with the expiry it sits beside, because it qualifies the claim line
/// above rather than opening a section: `status` has no headings, and a second
/// column of keys would be one. The way out is `claim`'s own sentence, taken
/// from `claim::way_out` rather than restated (TASK-38b384543551).
///
/// Plain text either way. What is said here is a state a reader must be able to
/// act on, so none of it is carried by colour (ADR-1f70ce2c3eac) — the same
/// bytes reach a terminal and a pipe.
fn also_claimed(
    out: &mut dyn Write,
    also: &[(ank_core::EntityId, crate::claim::ClaimRecord)],
    style: &crate::style::Style,
) {
    if also.is_empty() {
        return;
    }
    for (id, record) in also {
        let _ = writeln!(
            out,
            "  {} {} until {}",
            style.key("also"),
            style.id(&id.to_string()),
            record.expires
        );
    }
    let _ = writeln!(out, "  {}", crate::claim::way_out());
}

/// A live claim held by another identity, as a reader of `status` sees it.
///
/// Every field but the id is optional, and each `None` is a different thing not
/// known rather than a thing that is absent: a task the checkout does not carry
/// has no title, a claim seen on origin alone has no readable record, and a run
/// that never asked for the remote has no plane to report.
struct Held {
    id: ank_core::EntityId,
    title: Option<String>,
    /// `None` for a claim seen only on origin: `ls-remote` carries ref names
    /// and objects, never contents, and the fetch that would carry the record
    /// is the one a reader must not perform (ADR-47e2ac102f58).
    holder: Option<String>,
    /// When the claim was taken, `None` exactly where `holder` is
    /// (TASK-3c1622d65f0d).
    claimed: Option<String>,
    expires: Option<String>,
    /// `None` when the remote was not consulted, which is not the same answer
    /// as "here only".
    seen: Option<Seen>,
    /// The declared peer whose refs carry the claim, `None` for one of this
    /// corpus (ADR-67f7abf3657e).
    peer: Option<String>,
}

/// Which plane a claim was seen on, once both have been read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// Here and not on origin: this clone's claim has not reached the remote,
    /// which is the unsynchronised state §7 says is displayed rather than
    /// hidden.
    Here,
    /// On origin and never fetched here.
    Origin,
    Both,
}

impl Seen {
    fn word(self) -> &'static str {
        match self {
            Seen::Here => "here",
            Seen::Origin => "origin",
            Seen::Both => "both",
        }
    }
}

impl Held {
    /// The coordination facts, as one parenthesised group after the title: the
    /// title is what a reader scans for and the holder is what they act on, so
    /// the two do not run together into one sentence.
    fn state(&self) -> String {
        match (&self.holder, &self.expires) {
            (Some(holder), Some(expires)) => {
                let mut line = format!("{holder} until {expires}");
                if self.seen == Some(Seen::Here) {
                    line.push_str(", not on origin");
                }
                line
            }
            // No record to read, so nothing about a holder is said at all.
            _ => "on origin only".to_string(),
        }
    }
}

/// What `--remote` obtained.
enum Remote {
    /// The flag was not given, which is the default and the specified one: no
    /// network call is made at all.
    NotAsked,
    /// Every ref origin holds under `refs/ank/*`, as `ls-remote` gave them.
    Read(Vec<git::AnkRef>),
    /// The flag was given and there was no remote plane to read, with the
    /// sentence that says so and the command that changes it.
    Missing(String),
}

impl Remote {
    /// The claim refs, out of the namespace that was read.
    ///
    /// Derived rather than asked for separately, which is the whole economy of
    /// widening the pattern: one `ls-remote` answers both questions, and a
    /// second call would be a second round trip for a subset of bytes already
    /// in hand.
    fn claims(&self) -> Vec<ank_core::EntityId> {
        let Remote::Read(refs) = self else {
            return Vec::new();
        };
        refs.iter()
            .filter_map(|r| r.name.strip_prefix(crate::claim::CLAIMS_PREFIX))
            .filter_map(|rest| ank_core::EntityId::parse(rest).ok())
            .collect()
    }
}

/// Reads the `refs/ank/*` namespace off origin, once, with `ls-remote`.
///
/// **One round trip, and the pattern is the whole namespace on purpose**
/// (TASK-6596aae0713c). It was `refs/ank/claims/*`, because claims were the
/// only question asked of origin. Asking for `refs/ank/*` instead costs the
/// same single call -- `ls-remote` is one connection whatever the pattern
/// matches -- and it is what lets `status` say how far this checkout's refs
/// have drifted without adding a call to the verb read most often. A second
/// `ls-remote` for the second question would have been the one thing the
/// answer was not worth.
///
/// **Every failure is a warning and the local answer**, never a refusal: a
/// caller who asked for the remote plane and has none is in exactly the
/// situation `status` exists for, and the two reasons are separated because the
/// way out of each is a different command. No remote at all is level 0 and
/// nominal (§7); a remote that cannot be reached is a laptop off the network.
///
/// **With a remote named `ank`, the claims are read there** (ADR-b6fe84504ff2)
/// and the rest of the namespace off origin, which is two round trips where
/// there are two remotes to ask: origin's answer is kept for everything but
/// the claims it no longer carries, so the drift below compares each ref
/// against the remote that holds it. A clone with origin alone asks what it
/// always asked.
fn remote_refs(
    root: &std::path::Path,
    coordinated: bool,
    remotes: Option<crate::init::Remotes>,
) -> Remote {
    if !coordinated {
        return Remote::Missing(
            "no git repository here, so --remote has no plane to read (git init to coordinate)"
                .to_string(),
        );
    }
    if remotes.is_some_and(|r| r.ank) {
        return coordination_refs(
            root,
            remotes.is_some_and(|r| r.origin != crate::init::OriginFetch::NoOrigin),
        );
    }
    if !matches!(git::remote(root), Ok(Some(_))) {
        return Remote::Missing(
            "no remote named origin, so --remote answered on the local plane \
             (git remote add origin <url>)"
                .to_string(),
        );
    }
    match git::ls_remote_refs(root, git::ORIGIN, git::ANK_NAMESPACE_PATTERN) {
        Ok(refs) => Remote::Read(refs),
        Err(_) => Remote::Missing(
            "origin could not be read, so --remote answered on the local plane \
             (git ls-remote origin)"
                .to_string(),
        ),
    }
}

/// The plane `--remote` reads when a remote named `ank` carries the claims:
/// `refs/ank/claims/*` off it, and every other `refs/ank/*` off origin when
/// there is one.
fn coordination_refs(root: &std::path::Path, origin: bool) -> Remote {
    let ank = git::COORDINATION;
    let claims = format!("{}*", crate::claim::CLAIMS_PREFIX);
    let Ok(mut refs) = git::ls_remote_refs(root, ank, &claims) else {
        return Remote::Missing(format!(
            "{ank} could not be read, so --remote answered on the local plane \
             (git ls-remote {ank})"
        ));
    };
    if origin {
        match git::ls_remote_refs(root, git::ORIGIN, git::ANK_NAMESPACE_PATTERN) {
            Ok(rest) => refs.extend(
                rest.into_iter()
                    .filter(|r| !r.name.starts_with(crate::claim::CLAIMS_PREFIX)),
            ),
            Err(_) => {
                return Remote::Missing(
                    "origin could not be read, so --remote answered on the local plane \
                     (git ls-remote origin)"
                        .to_string(),
                )
            }
        }
    }
    Remote::Read(refs)
}

/// How far this checkout's `refs/ank/*` have drifted from origin's
/// (TASK-6596aae0713c).
///
/// **Two counts and no list.** `stale` is a ref both planes carry pointing at
/// different objects, which is the checkout holding a copy the remote has moved
/// past; `absent` is a ref origin holds that this checkout does not. Together
/// they are the state that is dangerous precisely because it is invisible: a
/// clone whose fetch refspec is `refs/heads/*` never updates `refs/ank/*`, so
/// its copy ages in silence while the remote moves, and an agent reading its
/// own refs has no way to learn they are a week old.
///
/// **Differ, and never "behind".** Deciding that origin is *ahead* of this
/// checkout means asking whether the local object is an ancestor of the remote
/// one, and the remote object is not in this clone -- `ls-remote` carries names
/// and objects, never contents, and the fetch that would carry them is the one
/// a reader must not perform (ADR-47e2ac102f58). So the honest word for a ref
/// whose two objects disagree is that they disagree, and the line says that.
///
/// **A ref this checkout holds and origin does not is not counted.** It is the
/// ordinary state of work that has not been pushed yet, it is already what
/// `seen: here` says of a claim, and the criterion names two numbers. A count
/// that mixed unpushed work into a staleness report would make the safe case
/// look like the dangerous one.
struct RefDrift {
    stale: usize,
    absent: usize,
}

impl RefDrift {
    /// Compared by name, then by object. Both sides come from the same two
    /// fields -- `for-each-ref` and `ls-remote` are asked for `%(refname)` and
    /// `%(objectname)` and for the pair `ls-remote` prints -- so there is
    /// nothing to normalise between them.
    fn measure(local: &[git::AnkRef], remote: &[git::AnkRef]) -> RefDrift {
        let here: std::collections::HashMap<&str, &str> = local
            .iter()
            .map(|r| (r.name.as_str(), r.object.as_str()))
            .collect();
        let mut stale = 0;
        let mut absent = 0;
        for r in remote {
            match here.get(r.name.as_str()) {
                Some(object) if *object == r.object => {}
                Some(_) => stale += 1,
                None => absent += 1,
            }
        }
        RefDrift { stale, absent }
    }

    fn level(&self) -> bool {
        self.stale == 0 && self.absent == 0
    }

    /// One line, and one line in the level case too: a reader who has to tell
    /// "level" from "never asked" by the absence of a line is reading silence,
    /// which is the rule the branch drift line above already follows.
    ///
    /// The way out is named only when there is something to close, and it is a
    /// **fetch**. Never a push: the whole reason this line exists is an agent
    /// who answered a stale copy with `git push origin +refs/ank/*:refs/ank/*`
    /// and force-updated eighty-three refs from a week-old snapshot. ank pushes
    /// each of its refs itself, one at a time, under `--force-with-lease`.
    fn line(&self) -> String {
        if self.level() {
            return "level with origin".to_string();
        }
        let mut parts = Vec::new();
        if self.stale > 0 {
            parts.push(format!("{} ref(s) origin has moved past", self.stale));
        }
        if self.absent > 0 {
            parts.push(format!(
                "{} ref(s) origin holds that are not here",
                self.absent
            ));
        }
        format!(
            "{} (git fetch origin \"+refs/ank/*:refs/ank/*\")",
            parts.join(", ")
        )
    }
}

/// The directory a glob is anchored at — `crates/ank-cli/**` gives
/// `crates/ank-cli`, and `docs/spec.md` gives itself.
///
/// A scope is globs and a perimeter is a path, so comparing the two means asking
/// where a glob lives. Everything from the first wildcard on says nothing about
/// that.
fn anchor_of(glob: &str) -> String {
    let cut = match glob.find(['*', '?', '[']) {
        Some(i) => &glob[..i],
        None => glob,
    };
    cut.trim_end_matches('/').to_string()
}
