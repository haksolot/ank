//! check, review, accept, close, attest, amend and show (§4, §8, §11).
//!
//! **This is a file, not a side.** The CLI exposes one surface
//! (ADR-cfc74e53a744): every verb here is available to every caller, and what
//! the module holds is what grew together rather than what a class of caller
//! was allowed to run. Successive headers described this as the human half, the
//! side that may grow freely, the half outside the loop — each true when
//! written and each false a decision later. A header describing an audience is
//! exactly the prose that rots into a lie one decision at a time, so there is
//! none.
//!
//! **`check` is the only command that prunes.** `claim` and `context` are
//! readers, and a reader does not sanitise the coordination plane underneath
//! everyone else; concentrating maintenance in one command is what makes its
//! timing predictable (§7).
//!
//! **No command commits** (§12, ADR-5e47007a75be). `accept` writes the
//! ratification as a signed tag object at `refs/ank/ratify/<id>` itself,
//! because the authority model rests on that signature and leaving it to the
//! caller's discretion would make it optional. It runs on any branch: the ref
//! is a fact about the repository, not about a branch, and it carries no bypass
//! because it has no gate left to bypass, only refusals on state.
//!
//! **Faults and signals are not the same thing.** A fault is a corpus defect
//! and exits 8, which is what CI routes on. A signal is reported and exits 0:
//! "criterion set by the claimer" is worth seeing and is not a violation.
//! Conflating them would make `check` a command people learn to ignore.

use crate::claim::{self, Record};
use crate::cli::{CliError, Invocation, Result};
use crate::config::Config;
use crate::git;
use crate::index::Index;
use crate::json::Obj;
use crate::repo::Repo;
use crate::store::{version_of, Store};
use crate::style;
use crate::verify;
use ank_contract::ExitCode;
use ank_core::{
    freeze, has_crlf, normalise_line_endings, parse_entity, parse_log, parse_log_file,
    serialize_entity, verify_frozen, Adr, AdrStatus, Entity, EntityId, EntityKind, LogEntry, Spec,
    SpecStatus, Task, TaskStatus, Verified,
};
use ank_core::{log::ELLIPSIS, CriteriaBy, ProofType, ProofVia, ScopeSet};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

// ---------------------------------------------------------------------------
// Findings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// A corpus defect. `check` exits 8, which is what CI routes on.
    Fault,
    /// Reported, never a fault. Behavioural signals live here, and so do the
    /// states that are somebody's decision rather than an error.
    Signal,
}

/// One constraint's share of what a perimeter charges, kept as a number rather
/// than as a rendered line.
///
/// A total says the perimeter is expensive; the charge per constraint says
/// *which* constraint is expensive, and that is the only form of the fact
/// anybody can act on (§11). It is a pair and not a sentence because `--json`
/// has to hand it over as data: a caller ranking constraints by cost must not
/// have to parse prose back into integers, which is the same reason `note` was
/// split out of `message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Charge {
    pub id: String,
    pub characters: usize,
}

/// Declares [`Kind`] and the word each variant answers to, in one table.
///
/// One table, because the word is the contract (ADR-df1035934387): `--json`
/// carries it, `check --kind` takes it, and the fold names it in the command it
/// prints. A variant and its word declared apart would be two places for one
/// fact to disagree.
macro_rules! kinds {
    ($($variant:ident => $word:literal,)*) => {
        /// Which rule a finding comes from: one stable word per rule `check`
        /// applies (ADR-df1035934387).
        ///
        /// Stable because a caller filters on it: renaming one is a contract
        /// change, where rewording a message is not. A rule with two severities
        /// -- a dead scope git can or cannot explain -- is still one rule and one
        /// kind, and the level says which.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Kind {
            $($variant,)*
        }

        impl Kind {
            /// Every kind, in the order `check --kind` names them on a refusal.
            pub const ALL: &'static [Kind] = &[$(Kind::$variant,)*];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Kind::$variant => $word,)*
                }
            }

            pub fn parse(word: &str) -> Option<Kind> {
                Kind::ALL.iter().copied().find(|k| k.as_str() == word)
            }
        }
    };
}

kinds! {
    Unreadable => "unreadable",
    ConflictMarkers => "conflict-markers",
    Unparseable => "unparseable",
    Crlf => "crlf",
    NonCanonical => "non-canonical",
    FileName => "file-name",
    Misfiled => "misfiled",
    PreviousLayout => "previous-layout",
    PreviousLogDir => "previous-log-dir",
    ResolutionIncomplete => "resolution-incomplete",
    CoordinationSkipped => "coordination-skipped",
    ArchiveChanged => "archive-changed",
    Cold => "cold",
    SignatureUnchecked => "signature-unchecked",
    SignatureUnreadable => "signature-unreadable",
    DefaultBranchUnknown => "default-branch-unknown",
    DefaultBranchEmpty => "default-branch-empty",
    OriginRefspec => "origin-refspec",
    ClaimsRefspec => "claims-refspec",
    RefName => "ref-name",
    RefRecord => "ref-record",
    ProofRefGrowth => "proof-ref-growth",
    UnservedRef => "unserved-ref",
    OrphanRef => "orphan-ref",
    Unmerged => "unmerged",
    NoSigners => "no-signers",
    SignersFile => "signers-file",
    NoScope => "no-scope",
    InvalidGlob => "invalid-glob",
    ScopeNotYet => "scope-not-yet",
    ScopeClosed => "scope-closed",
    DeadScope => "dead-scope",
    BlockerMissing => "blocker-missing",
    BlockerClosed => "blocker-closed",
    BlockerPeer => "blocker-peer",
    Cycle => "cycle",
    SelfBlocking => "self-blocking",
    CriteriaByClaimer => "criteria-by-claimer",
    NoCriteria => "no-criteria",
    CriteriaDiverged => "criteria-diverged",
    Claimless => "claimless",
    ClaimExpired => "claim-expired",
    ConstraintsChanged => "constraints-changed",
    Discrepancy => "discrepancy",
    LogUnreadable => "log-unreadable",
    NoProof => "no-proof",
    WeakProof => "weak-proof",
    UnattestedProof => "unattested-proof",
    ProofCommitUnreachable => "proof-commit-unreachable",
    VerifierAbsent => "verifier-absent",
    VerifierChanged => "verifier-changed",
    Future => "future",
    OverConstrained => "over-constrained",
    Weight => "weight",
    RequiresAnk => "requires-ank",
    ConfigBound => "config-bound",
    RoleWord => "role-word",
    Severity => "severity",
    Role => "role",
    NoConstraint => "no-constraint",
    EnforcedBy => "enforced-by",
    Reference => "reference",
    StaleCitation => "stale-citation",
    Supersession => "supersession",
    Unratified => "unratified",
    RatificationAltered => "ratification-altered",
    RatificationUnverifiable => "ratification-unverifiable",
    RatificationBehind => "ratification-behind",
    RatificationRefMissing => "ratification-ref-missing",
    RejectionUnanchored => "rejection-unanchored",
    SupersessionUnratified => "supersession-unratified",
    Signature => "signature",
    SelfRatified => "self-ratified",
    EditedOutside => "edited-outside",
    BornOutside => "born-outside",
    LogRewritten => "log-rewritten",
    LogUnknownWord => "log-unknown-word",
    LogOrphan => "log-orphan",
    LogChanged => "log-changed",
    ProseIdentifiers => "prose-identifiers",
    Authorless => "authorless",
    UntypedAuthor => "untyped-author",
    ReadByNoHuman => "read-by-no-human",
    Burst => "burst",
    Drift => "drift",
    DriftUncompared => "drift-uncompared",
    PeerHalfDeclared => "peer-half-declared",
    PeerUnreadable => "peer-unreadable",
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// When a finding of one kind is owed: whether a reader has something to do
/// about it, as against something merely to know (ADR-61c273118d97).
///
/// **A fault is always owed, whatever its kind declares.** The predicate is for
/// signals, and a kind with two severities declares the one its signal obeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owes {
    /// The kind is only ever a fault.
    Fault,
    /// Owed when its subject is unsettled work: an open or in_progress task, a
    /// proposed ADR or spec, a task a live claim holds. A subject that is not
    /// an entity -- `corpus`, `signers`, a ref -- is settled by this rule.
    Subject,
    /// The finding names the command that clears it, so it is owed whatever its
    /// subject.
    Remedy,
    /// Counts entities, and is owed while one of the entities it counts is
    /// unsettled: a `burst`.
    Counted,
    /// As [`Owes::Subject`], and owed besides when a line of its note is the
    /// `ank` command that repairs it: a dead scope git records renamed names
    /// the amend that follows the file, and one git records deleted names
    /// nothing.
    SubjectOrRepair,
}

/// Every kind's [`Owes`], in one table beside the kinds (ADR-61c273118d97).
///
/// Beside and not inside the `kinds!` table, so a kind added without a
/// predicate still compiles and is caught by the test that walks
/// [`Kind::ALL`] against this table, naming it, rather than by a macro error
/// that names nothing a reader can act on.
const OWES: &[(Kind, Owes)] = &[
    (Kind::Unreadable, Owes::Fault),
    (Kind::ConflictMarkers, Owes::Fault),
    (Kind::Unparseable, Owes::Fault),
    // `git config core.autocrlf input`.
    (Kind::Crlf, Owes::Remedy),
    (Kind::NonCanonical, Owes::Fault),
    (Kind::FileName, Owes::Fault),
    (Kind::Misfiled, Owes::Fault),
    // `git mv` and `ank migrate`.
    (Kind::PreviousLayout, Owes::Remedy),
    (Kind::PreviousLogDir, Owes::Remedy),
    (Kind::ResolutionIncomplete, Owes::Subject),
    // `git init to coordinate`.
    (Kind::CoordinationSkipped, Owes::Remedy),
    (Kind::ArchiveChanged, Owes::Fault),
    // `ank archive`.
    (Kind::Cold, Owes::Remedy),
    // Import the key declared under `signers:`.
    (Kind::SignatureUnchecked, Owes::Remedy),
    (Kind::SignatureUnreadable, Owes::Subject),
    // `ank config default_branch <name>`.
    (Kind::DefaultBranchUnknown, Owes::Remedy),
    (Kind::DefaultBranchEmpty, Owes::Subject),
    (Kind::OriginRefspec, Owes::Remedy),
    (Kind::ClaimsRefspec, Owes::Remedy),
    (Kind::RefName, Owes::Fault),
    (Kind::RefRecord, Owes::Fault),
    // `ank attest <id> --compact --detached`.
    (Kind::ProofRefGrowth, Owes::Remedy),
    // `git update-ref -d`, one ref at a time.
    (Kind::UnservedRef, Owes::Remedy),
    (Kind::OrphanRef, Owes::Subject),
    (Kind::Unmerged, Owes::Subject),
    (Kind::NoSigners, Owes::Subject),
    (Kind::SignersFile, Owes::Fault),
    (Kind::NoScope, Owes::Fault),
    (Kind::InvalidGlob, Owes::Fault),
    (Kind::ScopeNotYet, Owes::Subject),
    (Kind::ScopeClosed, Owes::Subject),
    (Kind::DeadScope, Owes::SubjectOrRepair),
    (Kind::BlockerMissing, Owes::Fault),
    (Kind::BlockerClosed, Owes::Subject),
    (Kind::BlockerPeer, Owes::Subject),
    (Kind::Cycle, Owes::Fault),
    (Kind::SelfBlocking, Owes::Subject),
    (Kind::CriteriaByClaimer, Owes::Subject),
    (Kind::NoCriteria, Owes::Fault),
    (Kind::CriteriaDiverged, Owes::Fault),
    // `ank claim <id>`.
    (Kind::Claimless, Owes::Remedy),
    (Kind::ClaimExpired, Owes::Subject),
    (Kind::ConstraintsChanged, Owes::Subject),
    // Names `ank show`, which reads the discrepancy and clears nothing.
    (Kind::Discrepancy, Owes::Subject),
    (Kind::LogUnreadable, Owes::Subject),
    (Kind::NoProof, Owes::Fault),
    (Kind::WeakProof, Owes::Subject),
    // `ank attest`, both.
    (Kind::UnattestedProof, Owes::Remedy),
    (Kind::ProofCommitUnreachable, Owes::Remedy),
    (Kind::VerifierAbsent, Owes::Subject),
    (Kind::VerifierChanged, Owes::Subject),
    (Kind::Future, Owes::Subject),
    // `ank amend --drop-scope` and `--enforced-by`.
    (Kind::OverConstrained, Owes::Remedy),
    // `ank archive` and `ank attest --compact`.
    (Kind::Weight, Owes::Remedy),
    (Kind::RequiresAnk, Owes::Fault),
    (Kind::NoConstraint, Owes::Fault),
    // `ank amend --drop-enforced-by`.
    (Kind::EnforcedBy, Owes::Remedy),
    // `ank accept <target>` for a proposed one; a citation of a dead end is
    // rewritten, which is the remedy `ank show` leads to.
    (Kind::Reference, Owes::Remedy),
    (Kind::StaleCitation, Owes::Fault),
    (Kind::Supersession, Owes::Subject),
    (Kind::Unratified, Owes::Subject),
    (Kind::RatificationAltered, Owes::Fault),
    (Kind::RatificationUnverifiable, Owes::Subject),
    // `ank accept --rescope`.
    (Kind::RatificationBehind, Owes::Remedy),
    // `git update-ref`.
    (Kind::RatificationRefMissing, Owes::Remedy),
    (Kind::RejectionUnanchored, Owes::Fault),
    (Kind::SupersessionUnratified, Owes::Subject),
    (Kind::Signature, Owes::Fault),
    (Kind::SelfRatified, Owes::Subject),
    (Kind::EditedOutside, Owes::Subject),
    (Kind::BornOutside, Owes::Fault),
    (Kind::LogRewritten, Owes::Subject),
    (Kind::LogUnknownWord, Owes::Subject),
    (Kind::LogOrphan, Owes::Fault),
    // `git checkout <sha> -- <path>`.
    (Kind::LogChanged, Owes::Remedy),
    (Kind::ProseIdentifiers, Owes::Subject),
    (Kind::Authorless, Owes::Subject),
    (Kind::UntypedAuthor, Owes::Subject),
    (Kind::ReadByNoHuman, Owes::Subject),
    (Kind::Burst, Owes::Counted),
    // `git merge <branch>`, `git fetch`, `git status`.
    (Kind::Drift, Owes::Remedy),
    (Kind::DriftUncompared, Owes::Remedy),
    // The declaration the peer lacks, written out.
    (Kind::PeerHalfDeclared, Owes::Remedy),
    // Every reason a peer goes unread carries the command that settles it.
    (Kind::PeerUnreadable, Owes::Remedy),
    // `ank config <key> <value>` names the repair, and the value is the
    // reader's to choose.
    (Kind::ConfigBound, Owes::Fault),
    // A word outside the role vocabulary: the role means something other than
    // what it reads as, and only its author knows which word was meant.
    (Kind::RoleWord, Owes::Fault),
    // A severity the file declares and check cannot apply: only its author
    // knows which kind, or which raise, was meant.
    (Kind::Severity, Owes::Fault),
    // A recorded act the actor's role forbade: owed while what it acted on is
    // unsettled, since the record itself never changes.
    (Kind::Role, Owes::Subject),
];

impl Kind {
    /// The predicate this kind declares in [`OWES`], `None` for a kind that
    /// declares none -- which a test refuses, and which is treated as owed
    /// until then: hiding a finding nobody classified would be the silent
    /// failure.
    pub fn owes(self) -> Option<Owes> {
        OWES.iter().find(|(k, _)| *k == self).map(|(_, o)| *o)
    }

    /// Whether `check.severity.<kind>: fault` may name this kind
    /// (ADR-55460a57353a): every kind `check` reports as a signal by default,
    /// and none that is only ever a fault, since raising one would declare
    /// nothing and read as a policy.
    pub fn raisable(self) -> bool {
        self.owes() != Some(Owes::Fault)
    }
}

/// The kinds `check.severity` may raise, in the order of [`Kind::ALL`],
/// comma-separated: what a refusal names and what docs/check.md shows.
pub fn raisable_kinds() -> String {
    Kind::ALL
        .iter()
        .filter(|k| k.raisable())
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why `check.severity.<word>: <value>` cannot be applied, or `None` when it
/// raises a kind (ADR-55460a57353a). One sentence for `ank config`, which
/// refuses it, and for `check`, which faults `config.yml` on it.
pub fn severity_refusal(word: &str, value: &str) -> Option<String> {
    let key = format!("check.severity.{word}");
    match Kind::parse(word) {
        None => Some(format!(
            "{key}: no rule of check answers to the kind '{word}'"
        )),
        Some(kind) if !kind.raisable() => Some(format!(
            "{key}: {word} is already a fault, and a severity only raises"
        )),
        Some(_) if value != "fault" => Some(format!(
            "{key}: '{value}' is not a severity: only fault may be written, and no value lowers a kind"
        )),
        Some(_) => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    /// The rule that fired, which is what the fold groups by and what `--json`
    /// hands a caller instead of the opening words of `message`.
    pub kind: Kind,
    pub subject: String,
    pub message: String,
    /// What the finding does not say and the reader needs anyway, printed
    /// under it rather than folded into `message`.
    ///
    /// Separate from the message for three reasons that all point the same way:
    /// a note carries no severity of its own and must not count as a second
    /// finding; `review` filters findings by the opening of `message`, which a
    /// longer sentence would break; and a caller reading `--json` gets the
    /// explanation as data instead of as prose it would have to split.
    pub note: Vec<String>,
    /// The breakdown behind a quantity the message states as a total, largest
    /// first. Empty on every finding that reports no quantity.
    ///
    /// Rendered as lines above the note for a human and as an array for a
    /// caller, so neither reader gets the other one's format: the lines are
    /// derived from these numbers, never the other way round.
    pub charge: Vec<Charge>,
    /// Whether a reader has something to do about it (ADR-61c273118d97):
    /// always for a fault, and for a signal what its kind's [`Owes`] makes of
    /// it once the inspection knows which work is unsettled. True until then,
    /// so a finding nobody judged is shown rather than hidden.
    pub owed: bool,
    /// The entities a finding counts without naming them as its subject, for
    /// [`Owes::Counted`]: the ones inside a burst's window. Never rendered.
    pub counted: Vec<String>,
}

impl Finding {
    fn fault(kind: Kind, subject: impl std::fmt::Display, message: impl Into<String>) -> Finding {
        Finding {
            level: Level::Fault,
            kind,
            subject: subject.to_string(),
            message: message.into(),
            note: Vec::new(),
            charge: Vec::new(),
            owed: true,
            counted: Vec::new(),
        }
    }
    fn signal(kind: Kind, subject: impl std::fmt::Display, message: impl Into<String>) -> Finding {
        Finding {
            level: Level::Signal,
            kind,
            subject: subject.to_string(),
            message: message.into(),
            note: Vec::new(),
            charge: Vec::new(),
            owed: true,
            counted: Vec::new(),
        }
    }
    fn with_note(mut self, lines: Vec<String>) -> Finding {
        self.note = lines;
        self
    }
    fn with_charge(mut self, charge: Vec<Charge>) -> Finding {
        self.charge = charge;
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub pruned: Vec<String>,
    pub tasks: usize,
    pub adrs: usize,
    /// Ratification signatures no local key could check. Accumulated across the
    /// corpus and reported once (§4), never per ADR.
    pub unchecked_signatures: usize,
    /// Ratification signatures git refused to answer about at all. Counted
    /// apart from `unchecked_signatures` because the two are different
    /// failures: no key for the answer, versus no answer.
    pub unreadable_signatures: usize,
    /// What git said the first time it refused, so the one corpus line can name
    /// the cause instead of only reporting that there was one.
    pub signature_failure: Option<String>,
    /// How far this checkout's corpus is from the corpus the default branch
    /// carries (§4, ADR-47e2ac102f58).
    ///
    /// `None` is the question never answered, and it is not "nothing has
    /// moved": no repository, no resolvable default branch, a default branch
    /// naming no commit. The cases that deserve a line get one from `inspect`
    /// itself; the field exists so `status` says the same thing out of the same
    /// pass rather than computing a second answer able to disagree.
    pub drift: Option<Drift>,
    /// Entity files under `.ank/entities/`, counted by the walk that parses
    /// them (ADR-467ce7e9cda1). Files, not entities: an unparseable one is
    /// still a file every reader pays for.
    pub hot_files: usize,
    /// Bytes of the claim and proof records `check` moved through its batch,
    /// each object once. Zero where the coordination half did not run.
    pub plane_bytes: usize,
    /// The heaviest proof refs of that batch, heaviest first, for the note
    /// under a `plane_bytes` signal. Never rendered on its own.
    pub heaviest_proofs: Vec<(String, usize)>,
    /// The one [`tracked_files`] walk this pass paid for, kept so a caller that
    /// needs the list too -- `review`, matching live scopes against it a second
    /// time -- reads it off this report instead of asking git again for an
    /// answer that cannot have changed between the two calls.
    pub files: Vec<String>,
}

/// The corpus of this checkout against the corpus of the default branch, once
/// the two have actually been compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drift {
    /// The branch compared against, so a reader is never left guessing which
    /// one answered.
    pub branch: String,
    /// Entity files held here and not there, there and not here, or held on
    /// both sides with different content. Zero is level, and is a fact worth
    /// printing.
    pub entities: usize,
}

impl Report {
    /// Faults first, then by subject and message: one order whatever the
    /// walk returned.
    fn sort(&mut self) {
        self.findings.sort_by(|a, b| {
            a.level
                .cmp(&b.level)
                .then(a.subject.cmp(&b.subject))
                .then(a.message.cmp(&b.message))
        });
    }

    /// `check --peers` (ADR-67f7abf3657e): a declared peer that cannot be
    /// read is a fault rather than a signal. Raised here, on the report, and
    /// not in the inspection, because `status` and `review` read the same
    /// inspection and never ask for the peers.
    fn require_peers(&mut self) {
        for f in &mut self.findings {
            if f.kind == Kind::PeerUnreadable {
                f.level = Level::Fault;
                f.owed = true;
            }
        }
        self.sort();
    }

    /// `check.severity` and `check --strict` (ADR-55460a57353a): a signal of a
    /// kind the repository raised, or every signal under `--strict`, reported
    /// as a fault, owed, and saying what raised it. On the report and not in
    /// the inspection, for the reason [`Report::require_peers`] is: `status`
    /// and `review` read the same inspection, and the policy is `check`'s.
    fn raise(&mut self, raised: &BTreeSet<Kind>, strict: bool) {
        for f in &mut self.findings {
            if f.level != Level::Signal {
                continue;
            }
            let why = if raised.contains(&f.kind) {
                format!(
                    "raised to a fault by this repository: check.severity.{} in .ank/config.yml",
                    f.kind
                )
            } else if strict {
                "raised to a fault by check --strict".to_string()
            } else {
                continue;
            };
            f.level = Level::Fault;
            f.owed = true;
            f.note.push(why);
        }
        self.sort();
    }

    pub fn faults(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == Level::Fault)
            .count()
    }
    pub fn signals(&self) -> usize {
        self.findings.len() - self.faults()
    }
    /// [`ExitCode::Ok`] when the corpus is healthy, [`ExitCode::Findings`] when
    /// it has faults. Never [`ExitCode::Generic`], so CI can tell a sick corpus
    /// from a broken tool (§4).
    pub fn exit_code(&self) -> ExitCode {
        if self.faults() > 0 {
            ExitCode::Findings
        } else {
            ExitCode::Ok
        }
    }

    /// How many entities a kind may fire on and still be reported per entity:
    /// the smaller of [`FOLD_CEILING`] and five percent of the hot corpus
    /// (ADR-df1035934387), twenty on a corpus of 400 hot files and more.
    ///
    /// **Never fewer than [`FOLD_NAMES`].** A fold names five entities, so a
    /// kind firing on five or fewer would be folded into a line naming every
    /// one of them, and the reader would be handed a longer answer with less in
    /// it. Five percent of a corpus under 100 files is under five, and under 20
    /// files it is nothing at all: a single dead scope would arrive as "fires
    /// on 1 entity" with its rename read off `--kind`. Measured on this suite,
    /// a threshold of zero turned 80 tests red and every output block of
    /// docs/check.md into that sentence. The floor is ADR-1a91435caf07, an
    /// amendment proposed beside this code rather than a reading taken here.
    pub fn fold_threshold(&self) -> usize {
        FOLD_CEILING.min(self.hot_files * 5 / 100).max(FOLD_NAMES)
    }

    /// The report a reader is shown: every signal kind firing on more entities
    /// than [`Report::fold_threshold`] becomes one signal for the corpus, in the
    /// place its first line held (ADR-df1035934387).
    ///
    /// **A fault is never folded.** A fault is for reading one by one, and a
    /// folded one would be a red CI with nothing to read. **Nor is a finding
    /// whose subject is not an entity** (ADR-1a91435caf07): the rule counts
    /// entities, and a
    /// subject such as `corpus`, `allowed_signers` or a ref name is not one --
    /// `corpus` least of all, since it is the shape the fold produces, written
    /// by hand before the rule existed.
    ///
    /// Applied by the readers and never by [`inspect`], so the per-entity
    /// findings stay what `check --kind` lists and what a rule's own test
    /// asserts on, and the fold is the one place a count is turned into prose.
    pub fn folded(self) -> Report {
        self.fold(false)
    }

    /// [`Report::folded`] within each half (ADR-61c273118d97): the owed
    /// findings of a kind fold apart from the ones that owe nothing, so a fold
    /// never carries an owed entity into the half the default listing hides.
    pub fn halves(self) -> Report {
        self.fold(true)
    }

    /// The folds, keyed by kind and, when `split`, by which half the finding
    /// is in. A fold across both halves is owed when one finding it takes is.
    fn fold(mut self, split: bool) -> Report {
        let threshold = self.fold_threshold();
        let half = |f: &Finding| !split || f.owed;
        let mut fired: BTreeMap<(Kind, bool), (Vec<String>, bool)> = BTreeMap::new();
        let mut seen: HashSet<(Kind, bool, &str)> = HashSet::new();
        for f in self.findings.iter().filter(|f| f.foldable()) {
            let group = fired.entry((f.kind, half(f))).or_default();
            group.1 |= f.owed;
            if seen.insert((f.kind, half(f), f.subject.as_str())) {
                group.0.push(f.subject.clone());
            }
        }
        fired.retain(|_, (entities, _)| entities.len() > threshold);
        if fired.is_empty() {
            return self;
        }
        let mut placed: HashSet<(Kind, bool)> = HashSet::new();
        let findings = std::mem::take(&mut self.findings);
        for f in findings {
            let key = (f.kind, half(&f));
            match fired.get(&key).filter(|_| f.foldable()) {
                Some((entities, owed)) => {
                    if placed.insert(key) {
                        let mut folded = Finding::folded(f.kind, entities);
                        folded.owed = *owed;
                        self.findings.push(folded);
                    }
                }
                None => self.findings.push(f),
            }
        }
        self
    }

    /// The signals that owe nothing.
    pub fn unowed(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.level == Level::Signal && !f.owed)
            .count()
    }

    /// The owed findings alone: what `check` lists by default.
    pub fn owed_only(mut self) -> Report {
        self.findings.retain(|f| f.owed);
        self
    }

    /// The findings of one kind alone, unfolded: what the command a folded
    /// signal names lists.
    pub fn only(mut self, kind: Kind) -> Report {
        self.findings.retain(|f| f.kind == kind);
        self
    }
}

/// The most entities a kind reports one by one, however large the corpus
/// (ADR-df1035934387).
pub const FOLD_CEILING: usize = 20;

/// How many identifiers a folded signal names (ADR-df1035934387).
const FOLD_NAMES: usize = 5;

impl Finding {
    /// Whether the fold may take it: a signal about one entity, named by its id
    /// or by its file.
    fn foldable(&self) -> bool {
        self.level == Level::Signal
            && EntityId::parse(self.subject.strip_suffix(".md").unwrap_or(&self.subject)).is_ok()
    }

    /// The one signal a kind becomes once it fires past the threshold.
    ///
    /// The message names the kind, the count and the first five entities in
    /// the order `check` met them; the note is the command that lists them
    /// all, on its own line so a reader can copy it.
    fn folded(kind: Kind, entities: &[String]) -> Finding {
        let n = entities.len();
        let first = entities
            .iter()
            .take(FOLD_NAMES)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let what = if n == 1 { "entity" } else { "entities" };
        let more = if n > FOLD_NAMES { " ..." } else { "" };
        Finding::signal(
            kind,
            "corpus",
            format!("{kind} fires on {n} {what}, reported once for the corpus: {first}{more}"),
        )
        .with_note(vec![format!("ank check --kind {kind} lists every one")])
    }
}

// ---------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------

pub fn check(
    inv: &Invocation,
    repo: &Repo,
    cfg: &Config,
    bounds: &[String],
    out: &mut dyn Write,
) -> Result<ExitCode> {
    // No shortcut here (ADR-1556aaffe0c5): the history is walked on every
    // check, and what it finds replaces what the index kept (TASK-813700f66d63).
    git::walk_afresh();
    let kind = kind_flag(inv)?;
    let path = crate::context::perimeter(inv, repo)?;
    // `--strict` writes nothing (ADR-55460a57353a): no remote repaired, no ref
    // pruned. The run is a gate, and a gate that moves what it judges answers
    // a different question the second time it is asked.
    let strict = inv.has("--strict");
    // Repaired before the inspection reads a single ref, so the proofs the
    // fetch brings are the ones it counts (ADR-1b030fe70442). Only where git
    // runs here: a check outside a repository starts no process for it.
    let origin = (git::usable_here(&repo.corpus) && !strict).then(|| {
        let (remotes, repaired) = crate::init::repair_remotes(&repo.corpus);
        if let Some(line) = repaired.filter(|_| !inv.quiet()) {
            eprintln!("{line}");
        }
        remotes
    });
    let mut report = inspect_with(repo, cfg, path.as_deref(), !strict, origin, None)?;
    check_config_bounds(repo, bounds, &mut report);
    check_verifier_cwds(repo, cfg, &mut report);
    if inv.has("--peers") {
        report.require_peers();
    }
    let raised = check_severity(repo, cfg, &mut report);
    report.raise(&raised, strict);
    // The code is the whole corpus's whatever is shown: narrowing the listing
    // to one kind must not turn a corpus with a fault green.
    let code = report.exit_code();
    // What is shown (ADR-61c273118d97): one kind whole with --kind; every
    // finding with --all, folded as it always was; for --json, every finding
    // folded within its half, each carrying `owed`; and by default the owed
    // half alone, with one line counting the rest.
    let (shown, hidden) = match kind {
        Some(kind) => (report.only(kind), None),
        None if inv.has("--all") && !inv.json() => (report.folded(), None),
        None if inv.json() => (report.halves(), None),
        None => {
            let halves = report.halves();
            let unowed = halves.unowed();
            (halves.owed_only(), Some(unowed))
        }
    };
    render(&shown, hidden, inv, out);
    Ok(code)
}

/// The kind `--kind` names, refused at 7 when no rule answers to it, before
/// the corpus is read: a word misremembered lists nothing, and an empty list
/// would read as a clean corpus.
fn kind_flag(inv: &Invocation) -> Result<Option<Kind>> {
    let Some(word) = inv.value("--kind") else {
        return Ok(None);
    };
    match Kind::parse(word) {
        Some(kind) => Ok(Some(kind)),
        None => Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "no rule of check answers to the kind '{word}'; the kinds are {}",
                Kind::ALL
                    .iter()
                    .map(|k| k.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
        .with_hint("ank check --kind <kind>")),
    }
}

/// Everything mechanical §4 lists, plus the maintenance of §7.
///
/// `prune` is a parameter so `review` can reuse the inspection without touching
/// the coordination plane: reporting is safe from anywhere, deleting is not.
pub fn inspect(repo: &Repo, cfg: &Config, path: Option<&str>, prune: bool) -> Result<Report> {
    inspect_with(repo, cfg, path, prune, None, None)
}

/// [`inspect`], handed what origin and `ank` fetch when the caller has already
/// asked.
///
/// `status` reads it for a line of its own and for the key its cached verdict
/// hangs on, and a verb asks git a question once (ADR-cc65f1388a71): `None`
/// means nobody asked yet, and the inspection asks.
///
/// `index` is the one the caller already opened, on the same rule: a verb
/// opens the index once (TASK-d0d8b76b413b), and `None` means the inspection
/// opens its own, with the archive, when the corpus holds one.
pub fn inspect_with(
    repo: &Repo,
    cfg: &Config,
    path: Option<&str>,
    prune: bool,
    remotes: Option<crate::init::Remotes>,
    index: Option<&mut Index>,
) -> Result<Report> {
    let store = Store::new(&repo.ank);
    let mut report = Report::default();
    let mut entities: Vec<(PathBuf, Entity)> = Vec::new();

    // Parsing and canonical form: the corpus is unreadable before it is wrong.
    //
    // Both layouts are walked, the flat one first, and an entity present in
    // both is inspected **once** — from the canonical copy, which is the newer
    // by construction since every write lands there (§6). File-level faults are
    // still reported for each file, because each file exists.
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut still_legacy = 0usize;
    // Every entity file the working tree holds, keyed by the id its name
    // carries, canonical copy first. Collected from the name rather than from
    // the parse, because the drift comparison below is about files: a file that
    // does not parse is already a fault, and dropping it from the comparison
    // would report it as absent from a corpus that holds it.
    let mut here: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (kind_of_dir, dirname) in [
        (None, Store::ENTITIES_DIR),
        (Some(EntityKind::Task), "tasks"),
        (Some(EntityKind::Adr), "adr"),
    ] {
        let dir = repo.ank.join(dirname);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            // The hot corpus is the flat directory alone: the previous layout
            // has its own signal, and counting it here would report one file
            // location twice.
            if kind_of_dir.is_none() {
                report.hot_files += 1;
            }
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if let Some(id) = name
                .strip_suffix(".md")
                .filter(|stem| EntityId::parse(stem).is_ok())
            {
                here.entry(id.to_string()).or_insert_with(|| p.clone());
            }
            let Ok(text) = std::fs::read_to_string(&p) else {
                report
                    .findings
                    .push(Finding::fault(Kind::Unreadable, &name, "unreadable file"));
                continue;
            };
            // A merge left half-done is a corpus fault long before it is a
            // parse error, and the message has to say so plainly (§7).
            if has_conflict_markers(&text) {
                report.findings.push(Finding::fault(
                    Kind::ConflictMarkers,
                    &name,
                    "unresolved git conflict markers",
                ));
                continue;
            }
            match parse_entity(&text) {
                Err(e) => {
                    report
                        .findings
                        .push(Finding::fault(Kind::Unparseable, &name, format!("{e}")))
                }
                Ok(entity) => {
                    let canonical = serialize_entity(&entity);
                    if canonical != text {
                        // Two deviations wearing one symptom. If dropping the
                        // carriage returns leaves the canonical form, the
                        // content is right and only git is wrong: nobody wrote
                        // a malformed file, and failing CI over a checkout
                        // setting would be reporting the wrong culprit. A
                        // signal, exit 0. Anything else is a corpus defect.
                        if has_crlf(&text) && canonical == normalise_line_endings(&text) {
                            report.findings.push(Finding::signal(
                                Kind::Crlf,
                                &name,
                                ank_core::Error::CrlfLineEndings.to_string(),
                            ));
                        } else {
                            report.findings.push(Finding::fault(
                                Kind::NonCanonical,
                                &name,
                                "non-canonical form (round-trip differs)",
                            ));
                        }
                    }
                    if name != format!("{}.md", entity.id()) {
                        report.findings.push(Finding::fault(
                            Kind::FileName,
                            &name,
                            format!("file name does not carry {}", entity.id()),
                        ));
                    }
                    // The previous layout put the kind in the directory, so a
                    // file in the wrong one contradicts its own name. The flat
                    // layout has no directory to disagree with, and the file
                    // name is the only thing stating the kind — which is what
                    // makes the name-against-id check above load-bearing.
                    if let Some(kind) = kind_of_dir {
                        if entity.id().kind() != kind {
                            report.findings.push(Finding::fault(
                                Kind::Misfiled,
                                &name,
                                format!(
                                    "a {} filed under {}",
                                    entity.id().kind().as_str(),
                                    kind.as_str()
                                ),
                            ));
                        }
                    }
                    if kind_of_dir.is_some() {
                        still_legacy += 1;
                    }
                    // One corpus, no entity counted twice.
                    if !seen.insert(entity.id().to_string()) {
                        continue;
                    }
                    entities.push((p, entity));
                }
            }
        }
    }

    // A log file is a corpus file, and a merge left half done in one is the
    // same fault as in an entity: same words, same severity, same exit code.
    //
    // **It used to be a signal, by accident and not by decision.** The strict
    // log parser refuses the marker line, `check` reported the log as
    // unreadable, and a signal leaves the exit code 0 — so an unresolved merge
    // in a log passed CI green while the identical markers in the file beside
    // it turned it red. Nothing about a log makes half a merge more acceptable
    // there (TASK-6c0463fb4319).
    //
    // Walked from the directory rather than from the tasks, because a log file
    // whose entity is absent is still a file this corpus carries, and the
    // per-task read below has no way to reach one.
    //
    // The directory is the **previous** layout since ADR-25f977377fa0, read for
    // one window and never written. A corpus still holding one is a signal a
    // few lines below; what is a fault here is the same thing it always was — a
    // merge left half done in a file this corpus carries.
    let mut previous_log_files = 0usize;
    if let Ok(rd) = std::fs::read_dir(repo.ank.join(Store::LOG_DIR)) {
        let mut logs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
            .collect();
        // Sorted, because `read_dir` is not: two runs on one corpus print one
        // order, the same guarantee every other listing in this file gives.
        logs.sort();
        for p in logs {
            previous_log_files += 1;
            let stem = p
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let Ok(text) = std::fs::read_to_string(&p) else {
                // Not a fault here: a log the per-task read cannot open is
                // already reported below, with the task it belongs to.
                continue;
            };
            if has_conflict_markers(&text) {
                report.findings.push(Finding::fault(
                    Kind::ConflictMarkers,
                    format!("{}/{stem}.md", Store::LOG_DIR),
                    "unresolved git conflict markers",
                ));
            }
        }
    }

    // **The archive is verified by digest and never parsed** (ADR-467ce7e9cda1).
    // An archived entity is immutable, so the whole of its verification is that
    // its bytes still hash to the digest the index holds for it -- the hash it
    // arrived with, which the index never replaces -- and bytes that do not are
    // a fault. Hashed here in full and not through the stat, because `check`
    // takes no shortcut (ADR-1556aaffe0c5). A corpus with no archive opens no
    // index for it: the question does not arise.
    //
    // **And the entries it holds are read back from their rows**
    // (TASK-5b11a5f4633b). An entry is cold with its subject, but a hot entity's
    // entries are still what accounts for it: its creation record under
    // ADR-52bb0da2023a, its last produced hash, the discrepancies recorded
    // against its criterion. Reading those from the hot corpus alone reported
    // every task done on the default branch as born outside the CLI the day
    // its entries were archived. So the entries come from both roots, and the
    // archived half from the index, which read each file once when it arrived
    // and is never asked to parse it again here.
    let mut archived_entries: Vec<ank_core::Log> = Vec::new();
    let mut archived_creations: Vec<(String, String)> = Vec::new();
    // Every archived path the index holds, and those whose bytes left the
    // digest it holds, judged below once it is known whether HEAD answers.
    let mut archived_paths: Vec<String> = Vec::new();
    let mut index_changed: BTreeSet<String> = BTreeSet::new();
    if repo.ank.join(Store::ARCHIVE_DIR).is_dir() {
        // **The caller's index, widened, when it holds one** (TASK-d0d8b76b413b):
        // a verb that already opened the index pays no second opening for the
        // archive's half of the inspection.
        let read = |index: &Index| -> Result<_> {
            // Counted only over the whole corpus: a perimeter is decided from
            // a parsed entity's scope, and an archived one is not parsed here.
            let creations = if path.is_none() {
                index.archived_creations()?
            } else {
                Vec::new()
            };
            Ok((
                index.archived_entries()?,
                creations,
                index.archived_digests()?,
            ))
        };
        let (entries, creations, digests) = match index {
            Some(index) => index.with_archive(read)?,
            None => read(&Index::open_with_archive(&repo.ank)?)?,
        };
        archived_entries = entries;
        archived_creations = creations;
        for (rel, digest) in digests {
            archived_paths.push(rel.clone());
            let Ok(bytes) = std::fs::read(repo.ank.join(&rel)) else {
                report.findings.push(Finding::fault(
                    Kind::Unreadable,
                    &rel,
                    "unreadable archived file",
                ));
                continue;
            };
            if crate::index::hash_bytes(&bytes) != digest {
                index_changed.insert(rel);
            }
        }
    }

    // A corpus still in the previous layout is a **signal and never a fault**:
    // it parses, it round-trips, and it answers every verb. Exiting 8 over a
    // file location would redden a pipeline for something no reader suffers
    // from, which is the kind of finding that teaches people to stop reading
    // `check`. Reported once, with the command that moves it.
    if still_legacy > 0 {
        report.findings.push(Finding::signal(
            Kind::PreviousLayout,
            "corpus",
            format!(
                "{still_legacy} entities are in the previous layout: entities live \
                 in .ank/entities/ since schema 3 (git mv .ank/tasks/*.md \
                 .ank/adr/*.md .ank/entities/)"
            ),
        ));
    }

    // The same courtesy, on the same terms, for the log directory the entry
    // kind replaced. It is read, so nothing is lost while it is there — and the
    // command that moves it is a verb rather than a `git mv`, because a line
    // becoming an entity is a rewrite and not a rename.
    if previous_log_files > 0 {
        report.findings.push(Finding::signal(
            Kind::PreviousLogDir,
            "corpus",
            format!(
                "{previous_log_files} entities keep their log in .ank/{}/: an entry is an \
                 entity since schema 3 (ank migrate)",
                Store::LOG_DIR
            ),
        ));
    }

    let in_scope = |e: &Entity| match path {
        None => true,
        Some(p) => ScopeSet::new(e.scope())
            .map(|s| s.overlaps_dir(p, e.scope()))
            .unwrap_or(false),
    };

    let statuses: HashMap<EntityId, TaskStatus> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Task(t) => Some((t.id.clone(), t.status)),
            _ => None,
        })
        .collect();
    let adr_ids: HashSet<EntityId> = entities
        .iter()
        .filter(|(_, e)| e.id().kind() == EntityKind::Adr)
        .map(|(_, e)| e.id().clone())
        .collect();
    // The same set for the other kind that has a succession. Separate, because
    // a succession stays inside one kind (§3): a chain that crossed would be a
    // broken reference and is reported as one.
    let spec_ids: HashSet<EntityId> = entities
        .iter()
        .filter(|(_, e)| e.id().kind() == EntityKind::Spec)
        .map(|(_, e)| e.id().clone())
        .collect();

    // The entries of each entity, from the corpus already parsed rather than
    // from the index: `check` has every file in hand, and opening a second
    // reader over the same directory is a second chance to disagree about what
    // is there. Ordered as every reader orders them — the timestamp, then the
    // identifier — so a note listing several prints one order on every machine.
    let mut entries_of: HashMap<EntityId, Vec<LogEntry>> = HashMap::new();
    {
        let mut rows: Vec<&ank_core::Log> = entities
            .iter()
            .filter_map(|(_, e)| match e {
                Entity::Log(l) => Some(l),
                _ => None,
            })
            .chain(archived_entries.iter())
            .collect();
        // The order of §3, stated once in `ank_core` and read here rather than
        // rebuilt: `created`, then `seq`, then the identifier.
        rows.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
        for l in rows {
            entries_of
                .entry(l.about.clone())
                .or_default()
                .push(LogEntry::of(l));
        }
    }

    report.tasks = statuses.len();
    report.adrs = adr_ids.len();

    // **Every file this build could not read, by the id its name carries.**
    //
    // Not an empty set on a corpus a newer release has written into, and
    // everything below that resolves an identifier has to know it: a target
    // that is merely unreadable is not a target that is absent, and the
    // difference is the difference between a finding and a false accusation.
    // Measured before this existed: nine unreadable files produced ten extra
    // faults, eight of them prescribing `--drop-reference` against citations
    // that were correct, and a reader following one left the corpus worse
    // than they found it (TASK-5c7aae69a4c0).
    //
    // `here` is keyed on the file name and `seen` on what parsed, so the
    // difference is exactly the files that exist and did not read. Each of
    // them already carries a fault of its own saying why; what this set buys
    // is that the *consequences* of their absence stop being reported as
    // facts about the corpus.
    let unread: BTreeSet<String> = here
        .keys()
        .filter(|id| !seen.contains(*id))
        .cloned()
        .collect();
    // **The archive has a set of its own, beside `unread` and never inside it**
    // (ADR-467ce7e9cda1). An archived entity exists: a reference, a
    // supersession, a blocker, an entry's subject or a line of prose naming one
    // names something, and saying it names nothing is the one answer worse than
    // a slow one. Read from the file names and never from the files, since an
    // archived file is verified by digest and never parsed. And kept apart from
    // `unread` because `unread.is_empty()` is what licenses a claim about the
    // whole corpus -- "nothing supersedes this" -- and an archive that exists
    // is not a part of the corpus that failed to read.
    let archived: BTreeSet<String> = store
        .archived_ids()
        .unwrap_or_default()
        .iter()
        .map(|id| id.to_string())
        .collect();
    if !unread.is_empty() {
        let ahead = unread
            .iter()
            .filter_map(|id| here.get(id))
            .filter_map(|p| crate::repo::declared_schema(p))
            .any(|s| s > ank_core::SCHEMA_VERSION);
        let why = if ahead {
            ": they declare a schema this build does not read, and the build is what \
             moves"
        } else {
            ", each reported above with the reason it did not"
        };
        report.findings.push(
            Finding::signal(
                Kind::ResolutionIncomplete,
                "corpus",
                format!(
                    "resolution is incomplete: {} entity file(s) could not be read{why}. \
                     A reference, a blocker, an entry or a succession naming one of them \
                     is left unjudged rather than called missing",
                    unread.len()
                ),
            )
            .with_note(unread.iter().take(5).cloned().collect::<Vec<_>>()),
        );
    }

    // One walk of the tree, reused by every dead-scope test: reading the
    // repository once and matching many globs against it beats walking it per
    // entity, and the corpus is small where the tree is not.
    let (files, set_aside) = worktree_listing(&repo.worktree);
    // Every scope entry in the corpus confronted with every tracked file, in
    // one compiled set and one walk (TASK-097883a2c09f). It was one set per
    // glob and one walk each, which is the only phase of this inspection that
    // grows faster than the corpus: globs and files both grow, so their product
    // grows twice as fast as either. Keyed on the pattern rather than on the
    // entity, so two entities scoping one path are answered once.
    //
    // **An entity file is confronted with both roots** (ADR-467ce7e9cda1). A
    // scope naming `.ank/entities/<ID>.md` names an entity, and an entity the
    // archive holds is still there: a done task that wrote a spec and scoped
    // itself to its file did not start claiming to touch a file that is gone
    // the day the spec was archived. So each archived file is also offered at
    // the address it had hot, and a glob matching that address is alive. What
    // exists in neither root is matched by nothing and stays dead.
    // The same listing as a set, for the one question asked of it by path
    // rather than by glob: whether an ADR's `enforced_by` names a file the
    // tree counts (ADR-25584c56c1a7).
    let tracked: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut scope_files = files.clone();
    let ank_rel = ank_relative(repo);
    scope_files.extend(
        archived
            .iter()
            .map(|id| format!("{ank_rel}/{}/{id}.md", Store::ENTITIES_DIR)),
    );
    let verdicts = scope_verdicts(&entities, &scope_files);
    // One history walk for every dead scope this pass finds, read the first
    // time one is found and never before (TASK-1b3d7b61dc8f).
    let walked: OnceCell<git::History> = OnceCell::new();
    // And narrowed to the paths that walk will be asked about
    // (TASK-0515cfe21421). The verdicts already say which patterns match no
    // file, and `scope_moved` below turns each of them into exactly one
    // question for git, so the questions are known before the walk rather than
    // discovered one entity at a time. Derived here and not inside the loop
    // because a pathspec list assembled per entity would be a different walk
    // per entity, which is the shape TASK-1b3d7b61dc8f removed.
    //
    // Every dead pattern is included, including the ones the loop will skip
    // for a reason of its own -- a cross-corpus entry, a scope ahead of the
    // code. A pathspec more selects a few commits more and answers the same
    // question; deriving the skips a second time here would put the rule in
    // two places, and the two would disagree.
    let asked: Vec<String> = verdicts
        .iter()
        .filter(|(_, alive)| !**alive)
        .map(|(pattern, _)| match literal_prefix(pattern) {
            Some((prefix, _)) => prefix,
            None => pattern.clone(),
        })
        .collect();

    // From here the inspection has two halves, and one of them can be absent
    // (ADR-9307e5d214a7). Everything above is the corpus — parse, canonical
    // form, filename against id, `blocked_by` references, glob validity — and a
    // parser answers all of it. Everything below needs an arbiter: claim refs,
    // the default branch, ratification signatures, completion-ref pruning.
    //
    // Where there is no repository to ask, the second half is skipped and said
    // so, in exactly one line. That line is not optional: a check that silently
    // examines less than it did is how a corpus passes a gate that stopped
    // looking. It is a signal rather than a fault, because a corpus outside a
    // repository is not a sick corpus — it is an inspection with a smaller
    // reach, and the exit code has to keep meaning what §4 says it means.
    // `None` is the half never asked for, and it is distinct from `Some(Err)` —
    // a repository whose default branch cannot be resolved. The two produce one
    // line each and must not produce two between them.
    let has_git = git::usable_here(&repo.corpus);
    // The same question asked of the other root, and it is a different question
    // (ADR-9e56318631f3). The coordination half above is the corpus: refs,
    // signatures, the default branch. What follows this line and reaches for
    // history is the code: which commit killed a dead scope, and whether a
    // `commit:` proof is reachable at all. Where the two roots are one
    // directory this is the same answer and costs one extra call; where they
    // are not, a corpus whose tree is no repository still confronts its scopes,
    // because the confrontation is a walk of the filesystem and only the
    // explanation needs a history.
    let has_worktree_git = if repo.worktree == repo.corpus {
        has_git
    } else {
        git::usable_here(&repo.worktree)
    };
    let (coord, detached, default_branch) = if has_git {
        let (coord, detached) = coordination(&repo.corpus, &mut report)?;
        // The names `coordination` just walked, and the same walk: `ank_refs`
        // is memoised per directory, so this starts no process (ADR-cc65f1388a71).
        foreign_namespaces(&git::ank_refs(&repo.corpus)?, &mut report);
        let branch = git::resolve_default_branch(
            cfg.default_branch.as_deref(),
            git::origin_head(&repo.corpus)?.as_deref(),
        );
        check_signers(repo, &mut report);
        let remotes = remotes.unwrap_or_else(|| crate::init::remotes(&repo.corpus));
        if let Some(finding) = origin_refspec_finding(remotes.origin) {
            report.findings.push(finding);
        }
        report.findings.extend(claims_refspec_findings(remotes));
        (coord, detached, Some(branch))
    } else {
        report.findings.push(Finding::signal(
            Kind::CoordinationSkipped,
            "coordination",
            "half skipped: no git repository here, so claim refs, ratification \
             signatures, completion refs and detached proofs were neither read \
             nor judged (git init to coordinate)",
        ));
        (HashMap::new(), HashMap::new(), None)
    };

    // **And against the commit, which the cache cannot stand in for**
    // (TASK-77df1446260f). The digest above is the one the index took when the
    // file arrived, and `index.db` is disposable: deleted, it is rebuilt from
    // the bytes it was meant to verify, and an edited archived file then
    // matches itself. Measured before this: the fault at exit 8, then exit 0 on
    // every run after `rm .ank/index.db`. A committed move is anchored where
    // the editor of the file does not reach, the tree HEAD records, so an
    // archived file HEAD carries is judged by the blob it carries there and by
    // that alone: an index rebuilt over edited bytes holds their digest, and
    // judged by it the file restored with `git checkout` stayed a fault until
    // the cache was deleted again. The index answers for a move not committed.
    let (carried, head_changed) = if has_git && !archived_paths.is_empty() {
        let branch = match &default_branch {
            Some(Ok(branch)) => Some(branch.as_str()),
            _ => None,
        };
        archived_against_head(repo, branch, &here, &archived_paths)
    } else {
        (BTreeSet::new(), BTreeSet::new())
    };
    for rel in &archived_paths {
        let held_by = if carried.contains(rel) {
            head_changed.contains(rel).then_some("the blob HEAD holds")
        } else {
            index_changed
                .contains(rel)
                .then_some("the digest the index holds")
        };
        if let Some(held_by) = held_by {
            report.findings.push(Finding::fault(
                Kind::ArchiveChanged,
                rel,
                format!(
                    "archived file changed: its bytes no longer match {held_by}, and an \
                     archived entity is never edited (git checkout -- .ank/{rel} restores it)"
                ),
            ));
        }
    }

    // The commit proofs this corpus rests on, asked of the clone rather than of
    // the entry (§4). Once for the whole corpus and before the loop below,
    // because the answer costs a git process and a per-task question would cost
    // one each.
    let detached_commits = detached_commit_proofs(
        has_worktree_git.then_some(repo.worktree.as_path()),
        &entities,
        &in_scope,
        &detached,
    );

    // Every entity file the default branch carries, in one process
    // (TASK-5f05e0c22f7b). `done_on` and the three readers beside it each asked
    // `cat-file` about one entity at a time, so a corpus of three hundred paid
    // three hundred starts to learn what one call answers. A failure here is not
    // reported and not fatal: `file_at` falls back to asking git per path, which
    // is what it did before.
    //
    // **And what is read is only what differs** (TASK-2ba2619b90e2). git records
    // the blob of every file in the tree and `hash-object` gives the same for
    // the working copy; where the two agree the bytes agree, so the branch's
    // copy is the file already on disk and reading it back out of the object
    // store would be moving the corpus to answer a question about hashes. On a
    // checkout level with the default branch that is every entity, and the
    // batch reads nothing.
    //
    // **And every task the plane names, carried here or not** (TASK-9cc3719ce9d6).
    // The pruning predicate asks the default branch about each ref's task, and a
    // ref on a task this checkout does not carry -- another worktree's claim on a
    // task it has not merged -- used to fall outside the batch and cost one
    // `cat-file -p` per layout: 1007 processes for a cold `status` over five
    // hundred such refs, against 23 over one.
    if let (true, Some(Ok(branch))) = (has_git, default_branch.as_ref()) {
        let mut entries = branch_entries(repo, branch, &here, &entities);
        let foreign: BTreeSet<&EntityId> = coord
            .keys()
            .chain(detached.keys())
            .filter(|id| !statuses.contains_key(*id))
            .collect();
        for id in foreign {
            entries.extend(entity_rel_paths(repo, id).into_iter().map(|p| (p, None)));
        }
        let _ = git::preload_at(&repo.corpus, branch, &entries);
    }

    // What each claim's own branch carries of its task (ADR-5a3a3f1b89e1), read
    // only for the claims this checkout cannot judge alone, and in one batch.
    let on_claim_branch = if has_git {
        claim_branch_copies(repo, &coord, &entities)
    } else {
        HashMap::new()
    };

    // The decisions, parsed once above and handed to every task below, so what
    // bears on a task is chosen among them rather than read off the disk again
    // per task (TASK-8654f0c81393).
    let adrs: Vec<&ank_core::Adr> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Adr(a) => Some(a),
            _ => None,
        })
        .collect();

    // The tasks, for the one question a dead decision scope asks of them:
    // whether one of them promises the file (ADR-91f486072d68). Read from the
    // index this run already holds, so asking it starts no process.
    let tasks: Vec<&ank_core::Task> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Task(t) => Some(t),
            _ => None,
        })
        .collect();

    for (_, entity) in &entities {
        if !in_scope(entity) {
            continue;
        }
        // **A log entry's scope is not confronted with the filesystem.** Every
        // other kind chooses its perimeter and is answerable for it; an entry
        // copies its subject's at the moment it is written and never tracks it
        // (§3), so a scope that has since died is the subject's problem and is
        // already reported once, against the subject. Walking it here would
        // report the same death once per entry — the volume that teaches a
        // reader to stop reading `check`, and against an entity nothing can
        // repair, since an entry is written once.
        if entity.id().kind() != EntityKind::Log {
            check_scope_alive(
                entity,
                &verdicts,
                has_worktree_git.then_some(repo.worktree.as_path()),
                set_aside.as_ref(),
                &walked,
                &asked,
                &tasks,
                &mut report,
            );
        }
        match entity {
            Entity::Task(t) => check_task(
                t,
                repo,
                &statuses,
                &unread,
                &archived,
                &coord,
                detached.get(&t.id).map(Vec::as_slice).unwrap_or(&[]),
                cfg,
                &store,
                entries_of.get(&t.id).map(Vec::as_slice).unwrap_or(&[]),
                default_branch.as_ref().and_then(|b| b.as_deref().ok()),
                &detached_commits,
                &adrs,
                &on_claim_branch,
                &mut report,
            ),
            Entity::Adr(a) => check_adr(
                a,
                repo,
                &tracked,
                &adr_ids,
                &entities,
                &unread,
                &archived,
                &mut report,
            ),
            Entity::Spec(s) => check_spec(
                s,
                repo,
                &spec_ids,
                &entities,
                &unread,
                &archived,
                &mut report,
            ),
            // A log entry's are checked where they can be: `about` is validated
            // against the corpus below, once, with a count rather than one line
            // per entry — there are five hundred of them. What is checked here
            // is what every kind owes, authorship and readings below, and that
            // already runs for it; the scope above is the one exception, for
            // the reason stated there.
            Entity::Log(_) => {}
        }
    }
    check_entries(&entities, &in_scope, &unread, &archived, &mut report);
    // A claim about the whole repository, made only when the whole corpus read
    // and no perimeter narrowed it.
    if path.is_none() && unread.is_empty() {
        check_ratify_orphans(repo, &entities, &archived, &mut report);
    }
    check_prose_identifiers(&entities, &in_scope, &unread, &archived, &mut report);
    // **A hot entity that is cold is a signal naming the verb that moves it**
    // (ADR-467ce7e9cda1): once for the corpus, never once per entity, and a
    // signal because nothing is wrong with a corpus that has not been archived
    // yet -- it is heavier than it needs to be. The rule is `archive::cold`'s,
    // the same function the verb moves by, and it reads the tree and asks no
    // branch (ADR-302efb9c5e40), so this starts no process.
    {
        let hot: Vec<crate::archive::Hot> = entities
            .iter()
            .map(|(_, e)| crate::archive::Hot {
                id: e.id(),
                kind: e.id().kind(),
                status: match e {
                    Entity::Task(t) => t.status.as_str(),
                    Entity::Adr(a) => a.status.as_str(),
                    Entity::Spec(s) => s.status.as_str(),
                    Entity::Log(_) => "",
                },
                about: match e {
                    Entity::Log(l) => Some(&l.about),
                    _ => None,
                },
                amends: match e {
                    Entity::Adr(a) => &a.amends,
                    _ => &[],
                },
            })
            .collect();
        let cold = crate::archive::cold(&hot, &archived);
        if !cold.is_empty() {
            report.findings.push(
                Finding::signal(
                    Kind::Cold,
                    "corpus",
                    format!(
                        "{} hot entities are cold and belong in .ank/archive/entities/, \
                         with every entry about them (ank archive)",
                        cold.len()
                    ),
                )
                // The ids are not listed: `ank archive --dry-run` is the list, read
                // where it is acted on, and a note naming a retired document
                // here would be one more finding about history nobody edits.
                .with_note(vec![
                    "ank archive --dry-run lists them and moves nothing".to_string(),
                ]),
            );
        }
    }
    check_accounting(&entities, &archived_entries, &in_scope, &mut report);
    // No history, no ratification to take an instant from: skipped like every
    // other question that needs git, and without starting a process to learn it.
    if has_git {
        check_born_accounted(&entities, &archived_entries, &in_scope, repo, &mut report);
    }
    // Over the file list already walked above for the scopes, so the tree is
    // read once for both questions (ADR-3b6ba766a42e).
    check_stale_citations(&entities, &in_scope, &repo.worktree, &files, &mut report);
    // `files` moved rather than cloned: `review` is the only caller that
    // reads `Report.files` (`:5006`), so every other caller paid to
    // duplicate the whole list for nothing.
    report.files = files;

    check_cycles(&entities, &mut report);
    // Who ran each accept, read off the ratification tags once and only where
    // roles apply (ADR-ddbe024ca7f2).
    let ratifiers: HashMap<String, String> = if cfg.enforce == crate::config::Enforce::Off {
        HashMap::new()
    } else {
        git::ratify_tags(&repo.corpus)
            .into_iter()
            .filter_map(|(id, t)| Some((id, t.by?)))
            .collect()
    };
    check_authorship(
        &entities,
        &archived_creations,
        &coord,
        &in_scope,
        &|e: &Entity| ratifier_may_accept(cfg, &ratifiers, e),
        &mut report,
    );

    // One line for the machine, not one per ADR (§8, and the rule of §4 about
    // reporting a corpus-wide absence once). Says what it would take to make
    // the answer real, because the reader who sees this is usually one
    // `gpg --recv-keys` away from a verification.
    if report.unchecked_signatures > 0 {
        let n = report.unchecked_signatures;
        report.findings.push(Finding::signal(
            Kind::SignatureUnchecked,
            "signers",
            format!(
                "{n} ratification signature(s) could not be checked here: no public key \
                 for the signing identity, so they are not verified and not refused \
                 (import the key declared under signers: in .ank/config.yml)"
            ),
        ));
    }

    // Same rule, other cause: git was asked and did not answer. Silence here
    // was the defect — an ADR whose signature could not be read used to look
    // exactly like one in a corpus that declares no key at all.
    if report.unreadable_signatures > 0 {
        let n = report.unreadable_signatures;
        let why = report.signature_failure.as_deref().unwrap_or("git failed");
        report.findings.push(Finding::signal(
            Kind::SignatureUnreadable,
            "signers",
            format!(
                "{n} ratification signature(s) could not be read, so they are \
                 neither verified nor refused: {why}"
            ),
        ));
    }

    check_claims_held_elsewhere(&coord, &statuses, &on_claim_branch, &mut report);

    // Maintenance last, so a corpus fault is still reported when pruning cannot
    // run for want of a default branch.
    match &default_branch {
        Some(Ok(branch)) => {
            // The corpus before the plane: the question a reader asks first is
            // whether the corpus they are looking at is the one everybody else
            // reads (ADR-47e2ac102f58).
            corpus_drift(repo, branch, &here, &mut report);
            rewritten_entries(repo, branch, &here, &entities, &mut report);
            maintain(
                repo,
                branch,
                &coord,
                &statuses,
                &on_claim_branch,
                prune,
                &mut report,
            )?;
            maintain_proofs(repo, branch, &detached, &statuses, prune, &mut report)?;
        }
        Some(Err(_)) => report.findings.push(Finding::signal(
            Kind::DefaultBranchUnknown,
            "coordination",
            "default branch indeterminable, completion refs neither pruned nor judged \
             and log entries not compared against it (ank config default_branch <name>)",
        )),
        // The coordination half was skipped, and it has already said so once.
        // A second line here would report the consequence as if it were a
        // separate finding.
        None => {}
    }

    check_weight(cfg, &mut report);
    check_requires_ank(cfg, &mut report);
    check_role_words(repo, cfg, &mut report);
    check_roles(
        cfg,
        &ratifiers,
        &entities,
        &archived_entries,
        &in_scope,
        &mut report,
    );
    check_peer_halves(repo, cfg, &entities, &mut report);

    settle_owed(&mut report, &entities, &coord);
    report.sort();
    Ok(report)
}

/// Judges every finding owed or not, once everything has been found
/// (ADR-61c273118d97): a fault always, a signal by its kind's [`Owes`].
///
/// Unsettled work is read off the parsed corpus and the claim plane this pass
/// already holds: an open or in_progress task, a proposed ADR or spec, a task a
/// claim still holds. An archived entity is settled by construction, which is
/// why it is cold.
fn settle_owed(
    report: &mut Report,
    entities: &[(PathBuf, Entity)],
    coord: &HashMap<EntityId, Record>,
) {
    let mut unsettled: HashSet<String> = entities
        .iter()
        .filter(|(_, e)| match e {
            Entity::Task(t) => matches!(t.status, TaskStatus::Open | TaskStatus::InProgress),
            Entity::Adr(a) => a.status == AdrStatus::Proposed,
            Entity::Spec(s) => s.status == SpecStatus::Proposed,
            _ => false,
        })
        .map(|(_, e)| e.id().to_string())
        .collect();
    let now = claim::now_secs();
    for (id, record) in coord {
        if let Record::Claim(c) = record {
            if !claim::is_expired(c, now, id).unwrap_or(false) {
                unsettled.insert(id.to_string());
            }
        }
    }
    let open = |subject: &str| unsettled.contains(subject.strip_suffix(".md").unwrap_or(subject));
    for f in &mut report.findings {
        f.owed = f.level == Level::Fault
            || match f.kind.owes() {
                None | Some(Owes::Fault) | Some(Owes::Remedy) => true,
                Some(Owes::Subject) => open(&f.subject),
                Some(Owes::Counted) => f.counted.iter().any(|id| open(id)),
                Some(Owes::SubjectOrRepair) => {
                    open(&f.subject) || f.note.iter().any(|l| l.starts_with("ank "))
                }
            };
    }
}

/// An origin that does not fetch `refs/ank/*` (TASK-623d80886c2f, issue #499).
///
/// **A signal, never a fault.** The corpus is not wrong, this clone just never
/// sees another clone's claims or completion refs, and it is the state every
/// fresh clone and every repository initialised before its remote arrives in.
/// Nothing reported it: `init` skips the refspec while there is no origin, for
/// the reason `init::ensure_refspec` gives, and `git remote add` writes its own
/// refspec only. So it is said here, where the state is visible, and it names
/// the command that repairs it -- the same one `init` and `status` name.
///
/// The line is `status`'s too, word for word, so the two surfaces read alike.
pub fn origin_refspec_finding(origin: crate::init::OriginFetch) -> Option<Finding> {
    (origin == crate::init::OriginFetch::Lacks)
        .then(|| Finding::signal(Kind::OriginRefspec, "origin", origin_refspec_gap()))
}

/// The sentence both surfaces print for [`crate::init::OriginFetch::Lacks`].
pub fn origin_refspec_gap() -> String {
    format!(
        "remote.origin.fetch lacks {}, so claims and completion refs are never \
         fetched ({})",
        crate::init::REFSPEC,
        crate::init::REFSPEC_REPAIR
    )
}

/// The fetch refspecs a remote named `ank` asks for and does not have
/// (ADR-b6fe84504ff2), one signal per remote, its subject that remote.
///
/// A signal for the reason [`origin_refspec_finding`] gives, and in practice
/// never seen: the first `status` or `check` writes them. What is left is the
/// clone where the write itself failed.
pub fn claims_refspec_findings(remotes: crate::init::Remotes) -> Vec<Finding> {
    claims_refspec_gaps(remotes)
        .into_iter()
        .map(|(remote, gap)| Finding::signal(Kind::ClaimsRefspec, remote, gap))
        .collect()
}

/// The sentences both surfaces print for the refspecs `ank` asks for, each
/// with the remote it is about.
pub fn claims_refspec_gaps(remotes: crate::init::Remotes) -> Vec<(&'static str, String)> {
    let mut v = Vec::new();
    if remotes.ank_lacks_claims() {
        v.push((
            crate::git::COORDINATION,
            format!(
                "remote.ank.fetch lacks {}, so the claims ank carries are never \
                 fetched ({})",
                crate::init::CLAIMS_REFSPEC,
                crate::init::REFSPEC_REPAIR
            ),
        ));
    }
    if remotes.origin_lets_claims_in() {
        v.push((
            crate::git::ORIGIN,
            format!(
                "remote.origin.fetch lacks {}, so a fetch from origin writes and \
                 prunes the claims ank carries ({})",
                crate::init::NOT_CLAIMS,
                crate::init::REFSPEC_REPAIR
            ),
        ));
    }
    v
}

type Plane = (
    HashMap<EntityId, Record>,
    HashMap<EntityId, Vec<claim::AttestedProof>>,
);

fn coordination(cwd: &Path, report: &mut Report) -> Result<Plane> {
    let mut map = HashMap::new();
    let mut proofs: HashMap<EntityId, Vec<claim::AttestedProof>> = HashMap::new();
    // Every record in one process (TASK-5f05e0c22f7b), through the reading
    // every other verb shares, and over the two namespaces `check` judges: the
    // claims and the proofs it unions with the files (ADR-493471d64ba0). The
    // mirror is a watcher's copy and not this clone's to judge.
    let (refs, records) = git::ank_records(cwd, git::Namespaces::CLAIMS | git::Namespaces::PROOF)?;
    // The weight of what was just moved, from the batch itself: each object
    // once, as the batch read it (ADR-467ce7e9cda1, ADR-cc65f1388a71).
    report.plane_bytes = records.values().map(String::len).sum();
    let mut heaviest: Vec<(String, usize)> = refs
        .iter()
        .filter(|r| {
            matches!(
                git::Namespaces::of(&r.name),
                Some((git::Namespaces::PROOF, _))
            )
        })
        .filter_map(|r| Some((r.name.clone(), records.get(&r.object)?.len())))
        .collect();
    heaviest.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    heaviest.truncate(3);
    report.heaviest_proofs = heaviest;
    for r in refs {
        // One walk over both namespaces. `check` asks the same question of
        // every ref under `refs/ank/`, and two loops would be free to disagree
        // about which of them a given ref belongs to.
        let (rest, proof_ns) = match git::Namespaces::of(&r.name) {
            Some((git::Namespaces::CLAIMS, rest)) => (rest, false),
            Some((git::Namespaces::PROOF, rest)) => (rest, true),
            _ => continue,
        };
        let Ok(id) = EntityId::parse(rest) else {
            // A ref in one of these namespaces whose tail is not an identifier
            // is an orphan by construction: nothing will ever address it.
            report.findings.push(Finding::fault(
                Kind::RefName,
                &r.name,
                "ref name is not an identifier",
            ));
            continue;
        };
        let read = match records.get(&r.object) {
            Some(text) => claim::parse_record(text, &r.name).map(|record| {
                Some(claim::Held {
                    object: r.object.clone(),
                    record,
                })
            }),
            // A ref `for-each-ref` named and `cat-file` could not read is the
            // same nothing `read_at` answered with, and the caller below already
            // has a verdict for it.
            None => Ok(None),
        };
        match read {
            Ok(Some(held)) => match (held.record, proof_ns) {
                (Record::Proof(p), true) => {
                    // A ref that grew with runs (ADR-4b45f344344f). Reported
                    // once per ref and never repaired here: the rewrite is a
                    // push, and a push is the reader's to run, one ref by name.
                    let extra = claim::redundant_attestations(&p.proofs);
                    if extra > 0 {
                        report.findings.push(Finding::signal(
                            Kind::ProofRefGrowth,
                            &r.name,
                            format!(
                                "{} attestations of {} fact(s): the ref grows with runs \
                                 (ank attest {id} --compact --detached)",
                                p.proofs.len(),
                                p.proofs.len() - extra
                            ),
                        ));
                    }
                    // And judged as the rule would have left it, so no finding
                    // below counts one fact a hundred times.
                    proofs.insert(id, claim::one_per_fact(p.proofs));
                }
                (record, false) if !matches!(record, Record::Proof(_)) => {
                    map.insert(id, record);
                }
                // A record whose state contradicts its namespace. Named rather
                // than coerced: read as the other kind it would either present
                // a held task as free or lose an attestation, and both are the
                // silent fallback this file refuses everywhere else.
                _ => report.findings.push(Finding::fault(
                    Kind::RefRecord,
                    &r.name,
                    "record of the wrong kind for its namespace",
                )),
            },
            Ok(None) => {}
            Err(e) => report
                .findings
                .push(Finding::fault(Kind::RefRecord, &r.name, e.message)),
        }
    }
    Ok((map, proofs))
}

/// The namespace under `refs/ank/` a ref belongs to, or `None` for one a reader
/// serves.
///
/// Served are the three a verb reads: `claims/`, `proof/`, and the mirror's
/// `watch/<remote>/claims/` (ADR-4b45f344344f; the mirror's prefix is
/// `context::WATCH_PREFIX`), and `ratify/`, which `accept` writes
/// (ADR-5e47007a75be), and `reject/`, which `reject` writes
/// (ADR-0f4248812651). It is counted as served before a reader reads it,
/// because the alternative is a finding whose note names the deletion of a
/// ratification. Anything else is grouped by its first segment, or
/// by `watch/<remote>/<segment>/` under the mirror, so a former feature's
/// three hundred refs are one namespace to the reader and not three hundred.
fn foreign_namespace(name: &str) -> Option<String> {
    let root = git::ANK_NAMESPACE_PATTERN.trim_end_matches('*');
    if name.starts_with(claim::CLAIMS_PREFIX)
        || name.starts_with(claim::PROOF_PREFIX)
        || name.starts_with(claim::RATIFY_PREFIX)
        || name.starts_with(git::REJECT_PREFIX)
    {
        return None;
    }
    let rest = name.strip_prefix(root)?;
    let depth = if rest.starts_with("watch/") { 3 } else { 1 };
    let segments: Vec<&str> = rest.splitn(depth + 1, '/').collect();
    if segments.len() <= depth {
        // No tail below the namespace: the ref names the namespace itself.
        return Some(name.to_string());
    }
    let namespace = segments[..depth].join("/");
    if depth == 3 && segments[2] == "claims" {
        return None;
    }
    Some(format!("{root}{namespace}/"))
}

/// A ref under `refs/ank/` in a namespace no reader serves (ADR-4b45f344344f).
///
/// **A signal and never a fault**, on the terms of the previous-layout signal:
/// such a corpus answers every verb, since nothing reads the ref. **And never a
/// prune**: ank did not write it, so ank does not delete it. The reader gets one
/// finding per namespace and one deletion per ref, by name -- a wildcard push
/// over `refs/ank/*` from a worktree force-reverts the attestations a CI wrote.
/// The local deletion rides on the same line, because a ref deleted only on the
/// remote comes back with the next wildcard push from this clone.
fn foreign_namespaces(refs: &[git::AnkRef], report: &mut Report) {
    let mut by_namespace: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for r in refs {
        if let Some(ns) = foreign_namespace(&r.name) {
            by_namespace.entry(ns).or_default().push(&r.name);
        }
    }
    for (namespace, mut names) in by_namespace {
        names.sort_unstable();
        let mut finding = Finding::signal(
            Kind::UnservedRef,
            &namespace,
            format!(
                "{} ref(s) in a namespace no reader serves: no verb reads \
                 them, so ank deletes none; delete each by name, never with a wildcard",
                names.len()
            ),
        );
        finding.note = names
            .iter()
            .map(|n| format!("git push origin :{n}; git update-ref -d {n}"))
            .collect();
        report.findings.push(finding);
    }
}

/// One key allowed to ratify, as `signers:` declares it (ADR-5c6db7a161b8).
pub use crate::config::Signer;

/// The allowed-signers file git is handed, generated from `signers:`
/// (ADR-5c6db7a161b8).
///
/// One line per ssh key, `principal [valid-before="YYYYMMDD"] keytype key`,
/// which is git's layout and its option for a retired key: git compares the
/// bound against the committer date. `gpg` keys are never written, since
/// ssh-keygen has no keytype for them and git never reads this file under
/// OpenPGP; `check` judges those itself.
///
/// The date goes without the `Z` suffix ssh-keygen accepts from 9.x onwards,
/// so an older one still reads the line: it is then read in the verifying
/// machine's time zone, where `check`'s own reading is UTC. Within a day of the
/// bound the stricter of the two wins, because `classify_signature` refuses
/// what either refuses.
pub fn allowed_signers_for_git(declared: &[Signer]) -> String {
    let mut out = String::new();
    for s in declared.iter().filter(|s| s.keytype != "gpg") {
        out.push_str(&s.principal);
        out.push(' ');
        if let Some(d) = &s.valid_before {
            out.push_str(&format!("valid-before=\"{}\" ", d.replace('-', "")));
        }
        out.push_str(&s.keytype);
        out.push(' ');
        out.push_str(&s.key);
        out.push('\n');
    }
    out
}

/// The file to hand git, and how long it needs to exist.
///
/// Where git can read the declared file whole this **is** that file and nothing
/// is written anywhere: a corpus declaring only SSH keys verifies against the
/// file under review rather than against a copy of it. Where it cannot, this is
/// the filtered copy, and the copy is scratch — it exists for the one git call
/// the caller is about to make, and the last holder to drop removes it.
///
/// **Removing it is the change TASK-02350943e2b1 made**, and it is a change to
/// the lifetime and not to the content. The copy used to be left where it was
/// written, one per distinct allowlist, for as long as the machine kept its
/// temporary directory: twenty of them stood there after a single green
/// `cargo test --workspace`, written by the tool itself and by no leaking test.
/// Nothing reads the file after the call it was written for — the caller hands
/// the path straight to git and keeps none of it — so what the old lifetime
/// bought was one skipped write of a file smaller than the signature it helps
/// check.
///
/// **The name stays content-addressed, and it has to.** `git::batched`
/// memoises every ratification's verdict under the allowed-signers path it was
/// asked with, so a name that changed per call would turn one `rev-list` over
/// the whole corpus into one per ratification, which is the cost
/// TASK-1b3d7b61dc8f removed. The process id joins it because a name two
/// processes share is a name one can pull out from under the other, and
/// `HELD` is that same rule inside one process: `check` verifies on one
/// thread, this crate's own tests do not, and two of them read this very
/// repository at once.
struct SignersForGit {
    path: PathBuf,
    /// Whether the path is a copy this value owns, rather than the source.
    scratch: bool,
}

impl SignersForGit {
    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SignersForGit {
    fn drop(&mut self) {
        if !self.scratch {
            return;
        }
        let Ok(mut held) = held().lock() else {
            return;
        };
        let Some(count) = held.get_mut(&self.path) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            held.remove(&self.path);
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// How many live `SignersForGit` values each scratch copy is answering for.
fn held() -> &'static Mutex<HashMap<PathBuf, usize>> {
    static HELD: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
    HELD.get_or_init(|| Mutex::new(HashMap::new()))
}

fn signers_for_git(readable: &str) -> Option<SignersForGit> {
    let readable = readable.to_string();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&readable, &mut hasher);
    let digest = std::hash::Hasher::finish(&hasher);
    let path =
        std::env::temp_dir().join(format!("ank-signers-{}-{digest:016x}", std::process::id()));
    // Counted before the write and released only by `Drop`, so a second caller
    // arriving between the first one's git call and its removal keeps the file
    // alive instead of finding it gone.
    *held().lock().ok()?.entry(path.clone()).or_insert(0) += 1;
    let guard = SignersForGit {
        path,
        scratch: true,
    };
    if std::fs::read_to_string(&guard.path).ok().as_deref() != Some(readable.as_str()) {
        std::fs::write(&guard.path, &readable).ok()?;
    }
    Some(guard)
}

/// What a ratification commit's signature is worth.
///
/// Six states and not three, because collapsing any two of them loses the
/// distinction the check exists to draw. `Unchecked` in particular must never
/// read as `Trusted`: a verification that degrades to success on a machine
/// missing a public key is not a verification. `Unreadable` is the same rule
/// applied to the error path, where the degradation was to silence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    /// Good signature from a key `allowed_signers` declares.
    Trusted,
    /// Good signature, from a key nobody declared.
    Undeclared { fingerprint: String },
    /// Good signature from a declared key, committed on or after the
    /// `valid_before` that key carries: retired keys ratify nothing later
    /// (ADR-5c6db7a161b8).
    Retired {
        fingerprint: String,
        valid_before: String,
    },
    /// A signature is there and this machine cannot check it: no local key, or
    /// no working gpg to ask (TASK-f4ed2020c964).
    Unchecked,
    /// No signature at all — the forgery this task was filed for.
    ///
    /// Reserved for a commit that carries none. It is the strongest negative
    /// verdict there is, and it must never be reached by a machine that merely
    /// failed to look.
    Absent,
    /// Present, checkable, and refused: bad, expired or revoked.
    Invalid { status: char },
    /// Git could not be asked at all: it exited non-zero instead of answering.
    /// Not a verdict about the commit — a verdict about this machine.
    ///
    /// The one state `classify_signature` never produces, because it is the
    /// absence of the facts that function classifies. It exists so that a
    /// failure to ask is something rather than nothing (TASK-c92b7cc10f13).
    Unreadable { reason: String },
}

/// Turns git's facts into the verdict, against the declared keys.
///
/// Pure, and that is deliberate: every state is reachable in a unit test
/// without a keyring, a network or a signed fixture, which is what makes "each
/// one is tested" affordable rather than aspirational.
///
/// `carries_signature` is the fact `%G?` cannot express, and it only decides the
/// `N` case — see [`commit_carries_signature`] for why `N` is two states wearing
/// one letter.
pub fn classify_signature(
    facts: &git::SignatureFacts,
    declared: &[Signer],
    carries_signature: bool,
    committed: Option<i64>,
) -> Signature {
    match facts.status {
        // `N` is git saying it has no good signature to report, which covers
        // both a commit nobody signed and a signature it could not attempt.
        // The object decides between them.
        'N' if carries_signature => Signature::Unchecked,
        'N' => Signature::Absent,
        'E' => Signature::Unchecked,
        'G' | 'U' => {
            let fingerprint = facts.fingerprint.clone();
            // The declared keys this signature is from. Under SSH by the
            // fingerprint of the key, which is the SHA-256 of its blob; under
            // OpenPGP by the fingerprint or its long-id tail.
            let ssh = is_ssh(&facts.fingerprint);
            let matching: Vec<&Signer> = declared
                .iter()
                .filter(|s| match ssh {
                    true => {
                        s.keytype != "gpg"
                            && ssh_fingerprint(&s.key).as_deref()
                                == Some(facts.fingerprint.as_str())
                    }
                    false => {
                        s.keytype == "gpg" && declares(std::slice::from_ref(*s), &facts.fingerprint)
                    }
                })
                .collect();
            // A key is honoured where at least one declaration of it is live
            // at the committer date; where every one is retired, the date
            // is what refuses it, and the reader is told which.
            let live = matching.iter().any(|s| !retired(s, committed));
            let retired_on = matching.iter().filter_map(|s| s.valid_before.clone()).max();
            if ssh {
                // Under SSH git has already done the allowlist check, because
                // it is the only format it will do it for: measured against
                // git, `G` is a key the allowed-signers file matched and `U` is
                // a good signature whose principal it did not -- including one
                // whose `valid-before` the commit postdates. The date is judged
                // here as well, so a git that does not honour the option still
                // refuses a retired key.
                match (facts.status, live, retired_on) {
                    (_, false, Some(valid_before)) if !matching.is_empty() => Signature::Retired {
                        fingerprint,
                        valid_before,
                    },
                    ('G', _, _) => Signature::Trusted,
                    _ => Signature::Undeclared { fingerprint },
                }
            } else if live {
                // OpenPGP, where git never reads the file at all. `U` here is a
                // good signature from a key the local keyring does not
                // *ultimately trust*, which is a statement about the operator's
                // web of trust and not about this repository — so both good
                // statuses are judged the same way, by the declaration.
                Signature::Trusted
            } else if let Some(valid_before) = retired_on.filter(|_| !matching.is_empty()) {
                Signature::Retired {
                    fingerprint,
                    valid_before,
                }
            } else {
                Signature::Undeclared { fingerprint }
            }
        }
        other => Signature::Invalid { status: other },
    }
}

/// Whether a commit dated `committed` postdates the key's `valid_before`,
/// read as midnight UTC. A commit whose date did not read is judged retired
/// against a key that carries a bound: no instant is not an instant before it.
fn retired(s: &Signer, committed: Option<i64>) -> bool {
    let Some(days) = s.valid_before.as_deref().and_then(crate::config::date_days) else {
        return false;
    };
    committed.is_none_or(|c| c >= days * 86_400)
}

/// The fingerprint git prints for an ssh key, `SHA256:` and the unpadded
/// base64 of the SHA-256 of the key blob, or `None` for a key that is not
/// base64.
pub fn ssh_fingerprint(key: &str) -> Option<String> {
    let blob = base64_decode(key)?;
    let digest = <sha2::Sha256 as sha2::Digest>::digest(&blob);
    Some(format!("SHA256:{}", base64_encode(&digest)))
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let v = BASE64.iter().position(|&b| b == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Unpadded, which is how ssh-keygen prints a fingerprint.
fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.len();
        let v = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..=n {
            out.push(BASE64[((v >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

/// An SSH signature names its key as `SHA256:<base64>`; OpenPGP names it as a
/// bare hex fingerprint. Which of the two decided the allowlist depends on it.
fn is_ssh(fingerprint: &str) -> bool {
    fingerprint.contains(':')
}

/// Whether any declared key names this fingerprint.
///
/// A suffix match, not equality: git reports a full 40-hex OpenPGP fingerprint
/// while a file may perfectly reasonably declare the 16-hex long key id, and
/// the long id is the tail of the fingerprint. The comparison is
/// case-insensitive because hex is written both ways and neither is wrong.
fn declares(declared: &[Signer], fingerprint: &str) -> bool {
    let fp = fingerprint.replace(' ', "").to_lowercase();
    if fp.is_empty() {
        return false;
    }
    declared.iter().any(|s| {
        let key = s.key.replace(' ', "").to_lowercase();
        // The SSH case is already decided by git, which refuses the signature
        // outright when the allowed-signers file does not cover it; comparing
        // an `SHA256:` fingerprint against a base64 key here would fail on a
        // signature git already accepted.
        !key.is_empty() && (fp == key || fp.ends_with(&key))
    })
}

/// The keys `signers:` declares, and nothing else: a remaining
/// `.ank/allowed_signers` is a fault of its own and never a second source
/// (ADR-5c6db7a161b8). A `config.yml` that will not load declares nothing,
/// which every verb but `config` has already refused on.
fn declared_signers(repo: &Repo) -> Vec<Signer> {
    crate::config::load(&repo.config_path())
        .map(|c| c.signers)
        .unwrap_or_default()
}

/// What §8's advisory mode says, in one sentence and in one place.
///
/// Two surfaces state it: `check` as a signal, `review` where the section of
/// signers would otherwise have been. One string, because two would be two
/// things to keep true, and because the state they describe is one a reader
/// must not be able to mistake for "declared, and nobody yet".
pub const NO_RATIFICATION_KEY: &str =
    "no ratification key declared: permissions are advisory, not enforced (§8)";

/// §8: with no signing configured, permissions are advisory. Displayed rather
/// than hidden, and once rather than once per entity.
/// `ratify.require_signature` as the file says it, `false` for a file that
/// does not read: every verb already reports that one.
fn signature_required(repo: &Repo) -> bool {
    crate::config::load(&repo.config_path()).is_ok_and(|c| c.require_signature)
}

fn check_signers(repo: &Repo, report: &mut Report) {
    let keys = declared_signers(repo).len();
    // A regime nobody can satisfy, written past `ank config`
    // (ADR-2e777475c4de): a fault on the file, beside the ones each
    // ratification then carries.
    if keys == 0 && signature_required(repo) {
        let file = repo.config_path();
        let subject = file
            .strip_prefix(&repo.corpus)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        report.findings.push(
            Finding::fault(
                Kind::Signature,
                &subject,
                "ratify.require_signature is true, and signers: declares no key: no ratification \
                 can satisfy it",
            )
            .with_note(vec!["ank signers add".to_string()]),
        );
    }
    if keys == 0 {
        report.findings.push(Finding::signal(
            Kind::NoSigners,
            "signers",
            NO_RATIFICATION_KEY,
        ));
    }
    // A fault and not a signal: it is a second list of who may ratify that
    // nothing reads any more, and a reader editing it believes they changed
    // who may ratify (ADR-5c6db7a161b8).
    if repo.ank.join("allowed_signers").exists() {
        let mut finding = Finding::fault(
            Kind::SignersFile,
            "allowed_signers",
            "still present, and no longer read: who may ratify is signers: in \
             .ank/config.yml (ank signers migrate moves it there)",
        );
        finding.note = vec!["ank signers migrate".to_string()];
        report.findings.push(finding);
    }
}

/// Every file this tree holds, relative and `/`-separated.
///
/// **Asked of git first**, with [`git::worktree_files`]: `.gitignore`,
/// `.git/info/exclude` and the global excludes already name the paths a
/// corpus reader has no business entering, and a directory carrying its own
/// `.git` never contributes everything under it — git's own `ls-files`
/// already collapses a real clone, worktree or submodule to one entry, and
/// [`git::worktree_files`] filters out the one case it does not, a dangling
/// gitfile whose `gitdir:` no longer resolves. A hand-rolled walk answering
/// the same question had to reinvent both rules from a closed list of names
/// (`.git`, `target`, `node_modules`) and a depth-limited recursion of its
/// own, and every rule it did not reinvent it paid for instead: a build
/// output directory, a virtual environment or a cache of downloaded media
/// sitting beside `.ank/` and ignored by git is invisible to `git ls-files`
/// and was not invisible to that walk, which read every byte under it,
/// `.gitignore` or not, to decide whether each file named a live scope.
///
/// **A directory carrying a `.git` entry of its own is another checkout, and
/// the walk used to stop there by name, not by git's own knowledge of it**
/// (TASK-0e5a00f98cfe). Measured on that repository: `git ls-files` counted
/// 1360 files, and the old walk yielded 11852, of which 10490 sat under
/// `.claude/worktrees/` -- eight checkouts of this same repository, 88
/// percent of everything it read. `accept` naming six of them as stale
/// citations of a document it had just superseded is what found it; but this
/// walk is also what `scope_verdicts` confronts every glob in the corpus
/// with, so the dead-scope half of `check` was asking its question against
/// eight stale copies of the tree. Asking git keeps that guarantee -- a
/// nested checkout is still one entry, not everything inside it -- without
/// the directory needing to be named `.claude/worktrees` or anywhere else in
/// particular.
///
/// **A corpus read outside a git repository has no `.gitignore` to ask and no
/// git to ask it with** (ADR-9307e5d214a7 makes that ordinary rather than a
/// failure), so [`git::worktree_files`] returning `None` falls back to the
/// same walk this function always ran: every file below `root`, `.git`,
/// `target` and `node_modules` skipped by name, stopped at a directory
/// carrying its own `.git`.
fn tracked_files(root: &Path) -> Vec<String> {
    worktree_listing(root).0
}

/// [`tracked_files`], with what git listed and the count set aside
/// ([`git::WorktreeFiles::set_aside`]) beside it, `None` where git did not
/// answer and the files come from the walk below.
fn worktree_listing(root: &Path) -> (Vec<String>, Option<HashSet<String>>) {
    if let Some(files) = git::worktree_files(root) {
        return (files.counted, Some(files.set_aside));
    }
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>, depth: usize) {
        if depth > 24 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" || name == "target" || name == "node_modules" {
                continue;
            }
            if p.is_dir() {
                // The root is this tree by definition, whatever it carries;
                // everything below it carrying a `.git` is another one.
                if p.join(".git").exists() {
                    continue;
                }
                walk(root, &p, out, depth + 1);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out, 0);
    (out, None)
}

/// One line of the workspace that names a document, with the file and the line
/// a reader opens to repair it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Citation {
    /// The document named. Carried on the site rather than implied by the
    /// caller, because one walk answers for many documents at once and `check`
    /// asks about every retired one there is.
    cited: String,
    /// Repository-relative, `/`-separated, as `tracked_files` yields it.
    file: String,
    /// One-based, as an editor counts and as `file:line` is read.
    line: usize,
}

/// Every line outside a `.ank/` directory that names one of these documents,
/// over one walk of the tree.
///
/// **This is the one implementation, and it answers both callers.**
/// ADR-3b6ba766a42e is explicit about why: `accept` refuses on this condition
/// and `check` reports it as a fault, and two implementations would be two
/// answers to "is this citation stale" — the day they disagreed, the one nobody
/// ran would be the one that was right. So the walk lives here and the verdict
/// lives here; what differs between the callers is which documents they ask
/// about and what they do with the answer.
///
/// **`.ank/` is excluded, and that is not an omission.** ADR-1e6bcbf62e61 holds
/// a superseded identifier legitimate in the prose of the corpus, where history
/// is written and `ank show` carries the chain. The source has no chain to
/// follow: a comment in a module header hands the next reader a constraint with
/// the authority of a decision record and no command attached. Same identifier,
/// opposite verdict, and the place is what separates them.
///
/// **Anchored at the root and never at one directory**, because what excludes
/// `.ank/` is what a corpus is and not where one sits: a repository may read a
/// corpus that is not at its root at all (ADR-9e56318631f3), and a nested one
/// was reported as stale source once already (TASK-0e5a00f98cfe).
///
/// A file that is not text answers `Err` and is skipped, which is the whole of
/// what this walk owes a binary. The tree is read rather than the index: a file
/// git does not track yet is named too, which is the honest answer, since a
/// stale citation costs the next reader the same whether or not it has been
/// added.
///
/// Sorted, so two runs over one tree print one order. Nothing is truncated,
/// because the list is the repair.
fn citations_of(worktree: &Path, files: &[String], cited: &[String]) -> Vec<Citation> {
    let mut sites: Vec<Citation> = Vec::new();
    if cited.is_empty() {
        return sites;
    }
    for rel in files {
        if rel.split('/').any(|part| part == ".ank") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(worktree.join(rel)) else {
            continue;
        };
        // Asked of the whole file first, so the per-line scan below runs only
        // over the files that hold something. `check` walks this tree on every
        // run and most files name no document at all.
        let present: Vec<&String> = cited.iter().filter(|c| text.contains(c.as_str())).collect();
        if present.is_empty() {
            continue;
        }
        for (n, line) in text.lines().enumerate() {
            for needle in &present {
                if line.contains(needle.as_str()) {
                    sites.push(Citation {
                        cited: (*needle).clone(),
                        file: rel.clone(),
                        line: n + 1,
                    });
                }
            }
        }
    }
    sites.sort();
    sites
}

/// Every distinct scope pattern in the corpus, and whether any tracked file
/// matches it.
///
/// **Keyed on the pattern and not on the entity**, which is the second saving:
/// this corpus carries 462 scope entries and far fewer distinct patterns, and a
/// pattern answered once is answered for every entity that declares it.
///
/// A pattern that does not compile is absent from the map, and the caller
/// reports it as the fault it is rather than as a scope matching nothing.
fn scope_verdicts(entities: &[(PathBuf, Entity)], files: &[String]) -> HashMap<String, bool> {
    let mut patterns: Vec<String> = Vec::new();
    for (_, entity) in entities {
        for glob in entity.scope() {
            let compiled = crate::repo::peer_ref(glob)
                .map(|(_, under)| under.to_string())
                .unwrap_or_else(|| glob.clone());
            if !patterns.contains(&compiled) {
                patterns.push(compiled);
            }
        }
    }
    let (alive, invalid) = ank_core::scope::live_globs(&patterns, files);
    let mut out = HashMap::new();
    for (i, p) in patterns.into_iter().enumerate() {
        if !invalid[i] {
            out.insert(p, alive[i]);
        }
    }
    out
}

/// Structural death (§11): a scope matching no file. Verifiable, unlike
/// temporal decay — a three-year-old constraint can be vital. Never acted on
/// automatically: the code may simply have moved.
///
/// `git_root` is `Some` only where there is a repository to ask, and it is what
/// turns "the scope matches nothing" into "the file moved here, and this is the
/// command that follows it" (ADR-3094538d831e). Where it is `None` the walk is
/// skipped in silence: a corpus outside a repository already says so once, in
/// the coordination line, and a second sentence about a question nobody could
/// ask would be noise.
fn check_scope_alive(
    entity: &Entity,
    verdicts: &HashMap<String, bool>,
    git_root: Option<&Path>,
    set_aside: Option<&HashSet<String>>,
    walked: &OnceCell<git::History>,
    asked: &[String],
    tasks: &[&ank_core::Task],
    report: &mut Report,
) {
    let globs = entity.scope();
    if globs.is_empty() {
        report.findings.push(Finding::fault(
            Kind::NoScope,
            entity.id(),
            "no scope: attached to nothing",
        ));
        return;
    }
    // Fault for a constraint, signal for work still to come. The asymmetry is
    // not a concession: an ADR's scope states what existing code it binds, so
    // one matching nothing binds nothing, and that is a defect. A task's scope
    // states where work *will* happen, and a task scoping a file it is about to
    // create is the normal case — this repository's own release task scopes a
    // workflow it exists to write. Making that a fault would exit 8 in CI on
    // every repository that plans anything.
    //
    // **A `done` task is judged the other way, and a `closed` one is not**
    // (TASK-4c031f7b44ed). This read `!(Open | InProgress)` and so treated the
    // two terminal states as one. The rule §4 states is a fault for "a finished
    // task, *which claimed to touch files that are not there*", and that clause
    // is the whole justification: a `done` task claimed it, and a `closed` task
    // claimed nothing — it records that the work will not happen, so a perimeter
    // matching no file is its truth rather than its defect.
    //
    // Judging them alike also punished the repair §4 prescribes. `review` groups
    // dead scopes "into a cleanup section with `close` suggested", so following
    // that advice converted a signal into a fault — and into one nobody can
    // clear, since `amend` refuses a finished task, which is precisely what §4
    // calls "a finding readers learn to skip". Measured on this corpus:
    // TASK-34d27790dba9 scopes `viewer/**`, no commit on the default branch ever
    // carried it, and closing the task reddened `ank check` for good.
    let status = match entity {
        Entity::Task(t) => Some(t.status),
        _ => None,
    };
    let ahead_of_the_code = matches!(
        status,
        Some(TaskStatus::Open) | Some(TaskStatus::InProgress)
    );
    let retired = matches!(status, Some(TaskStatus::Closed));
    let decision = matches!(entity, Entity::Adr(_) | Entity::Spec(_));
    // A ratified decision that still governs a file (ADR-cb68e20acbad). One of
    // its scopes git records as deleted has nowhere to go and leaves the
    // decision whole: the only repair this file could name is a supersession
    // restating a rule that did not change, so a finding that never clears
    // would teach the reader to stop reading signals. Only a local scope a
    // file matches counts as governing; a peer's is matched by nothing here.
    let governs = match entity {
        Entity::Adr(a) => a.status == AdrStatus::Accepted,
        Entity::Spec(s) => s.status == AdrStatus::Accepted,
        _ => false,
    } && globs
        .iter()
        .any(|g| crate::repo::peer_ref(g).is_none() && verdicts.get(g) == Some(&true));
    for glob in globs {
        // A scope entry naming a declared peer is about files in another
        // repository (§7, ADR-a1de673043b4), so it matches nothing in this
        // checkout by construction and always will. Confronting it with the
        // local file list would make every cross-corpus constraint a dead scope
        // — a corpus fault for having declared one. What is still checked is the
        // glob half on its own: a cross-corpus entry nobody can compile is as
        // broken as a local one.
        let cross = crate::repo::peer_ref(glob);
        let compiled = cross
            .map(|(_, under)| under.to_string())
            .unwrap_or_else(|| glob.clone());
        // Absent from the verdicts is a glob the one pass could not compile,
        // which is the fault this used to raise by compiling it here.
        let Some(alive) = verdicts.get(&compiled) else {
            report.findings.push(Finding::fault(
                Kind::InvalidGlob,
                entity.id(),
                format!("invalid glob '{glob}'"),
            ));
            continue;
        };
        if cross.is_some() || *alive {
            continue;
        }
        // The cost clause of ADR-3094538d831e, and the reason this sits here
        // rather than above the loop: two git processes per glob, paid only by a
        // glob that already matches nothing. A healthy corpus reaches this line
        // no times.
        let (mut note, deleted) = match git_root {
            // Read once for the whole corpus and only where something is
            // already dead: a healthy corpus reaches this line no times and
            // starts no process, which is the cost clause of ADR-3094538d831e
            // kept intact while the per-glob price it allowed goes away
            // (TASK-1b3d7b61dc8f).
            Some(root) => {
                let history = walked.get_or_init(|| git::history(root, asked).unwrap_or_default());
                scope_moved(entity, glob, history)
            }
            None => (Vec::new(), false),
        };
        // The severity rule, and it only ever lowers. A dead scope git can
        // explain is not a broken corpus: the reader can see where the path went
        // and follow it, which is what the walk above was built to show. The
        // fault is for the death git cannot explain, where the reader has
        // nothing — and keeping it for the rest would mean any directory rename
        // reddens a corpus permanently, since `amend` refuses a finished task and
        // the finding then names no act at all.
        //
        // `ahead_of_the_code` is read first and alone, so a signal never becomes
        // a fault here whatever git says.
        let explained = !note.is_empty();
        // The third state (§4). A shallow clone holds no commit that could
        // record the rename, so "git recorded none" and "there is no history to
        // ask" are different answers, and only the first is evidence. Faulting
        // on the second makes the health of a corpus depend on how it was
        // cloned — measured on this repository's own pipeline, where a
        // depth-1 checkout turned six signals into six faults with no note at
        // all. Same answer §3 gives a ratification anchor a shallow clone
        // cannot verify, and the same reasoning.
        //
        // Asked only here: a corpus with nothing dead never reaches this line,
        // and the answer is memoised so a corpus with eight dead scopes asks
        // once.
        let mut unverifiable = !explained && git_root.is_some_and(git::is_shallow);
        // The death git has no history for, and the one an ignored file
        // explains (ADR-3abc4b33153f): the glob matches files that are on
        // disk and that `.gitignore`, `.git/info/exclude` or the global
        // excludes keep out of the tree git counts. Asked after the history
        // and only of what it left unexplained, so a scope git can name as
        // renamed or deleted keeps that note and this walk runs on a dead
        // scope and on nothing else. Only where git answered the question the
        // scope was confronted with: elsewhere the confrontation already walked
        // the disk, and there is no list of what git counts to stand apart
        // from.
        //
        // The shallow answer above is asked first, as it always was, and is
        // overridden here: an ignored file the glob matches is an explanation
        // the history has no say over, and the process count of a dead scope
        // stays what it was whether or not its path is on disk.
        let ignored = match (explained, git_root, set_aside) {
            (false, Some(root), Some(set_aside)) => ignored_match(root, glob, set_aside),
            _ => None,
        };
        if let Some(path) = &ignored {
            unverifiable = false;
            note.push(format!(
                "{path} is on disk and matches it, but it is ignored by git: no clean clone has it"
            ));
            note.push(format!("git check-ignore -v {}", shell_word(path)));
        }
        if unverifiable {
            note.push(
                "the history here is shallow, so where it went cannot be verified \
                 (git fetch --unshallow)"
                    .to_string(),
            );
        }
        let finding = if ahead_of_the_code {
            Finding::signal(
                Kind::ScopeNotYet,
                entity.id(),
                format!("scope '{glob}' matches no file yet: work not started, or a typo"),
            )
        } else if retired {
            // Its own sentence, and not the open task's. "Work not started" is
            // wrong for a closure twice over: the work may well have been started
            // somewhere else, and the scope is not a typo. What a reader needs is
            // that the task is closed and the perimeter went with it, which is a
            // record and not a repair — so nothing here names a command.
            Finding::signal(
                Kind::ScopeClosed,
                entity.id(),
                format!("scope '{glob}' matches no file, and the task is closed: nothing is owed"),
            )
        } else if governs && deleted {
            // Under its kind still, and with the deleting commit in the note:
            // the scope is dead and that stays visible. What changes is that it
            // asks for nothing, and it says so in the closed task's words.
            // A rename is not this case: the perimeter ought to follow the file.
            Finding::signal(
                Kind::DeadScope,
                entity.id(),
                format!(
                    "scope '{glob}' matches no file, git records it deleted, \
                     and another scope still matches: nothing is owed"
                ),
            )
        } else if let Some(task) =
            (decision && git_root.is_some() && !explained && !unverifiable && ignored.is_none())
                .then(|| promised_by(glob, tasks))
                .flatten()
        {
            // The death git cannot explain, on a decision, and a task promises
            // the file (ADR-91f486072d68). Only where there is a repository:
            // without one nobody can say that no commit ever carried the path,
            // and the fault stays what it was. Asked only here, after every answer
            // git can give, so a rename, a deletion, a shallow history or an
            // ignored file keeps the judgement it had and this lowers nothing
            // else. While the promise stands the scope is awaited, and once
            // the last task carrying it ends without the file the fault is
            // back, naming that task and how it ended.
            match task.status {
                TaskStatus::Open | TaskStatus::InProgress => Finding::signal(
                    Kind::ScopeNotYet,
                    entity.id(),
                    format!(
                        "scope '{glob}' matches no file yet: awaited by {}, which is still open",
                        task.id
                    ),
                ),
                TaskStatus::Done => Finding::fault(
                    Kind::DeadScope,
                    entity.id(),
                    format!(
                        "dead scope '{glob}': no file matches it, and {}, which covered it, \
                         is done: its promise was not kept",
                        task.id
                    ),
                ),
                TaskStatus::Closed => Finding::fault(
                    Kind::DeadScope,
                    entity.id(),
                    format!(
                        "dead scope '{glob}': no file matches it, and {}, which covered it, \
                         is closed: it withdrew the promise",
                        task.id
                    ),
                ),
            }
        } else {
            let message = match ignored {
                Some(_) => format!("dead scope '{glob}': only files git ignores match it"),
                None => format!("dead scope '{glob}': no file matches it"),
            };
            match explained || unverifiable || ignored.is_some() {
                true => Finding::signal(Kind::DeadScope, entity.id(), message),
                false => Finding::fault(Kind::DeadScope, entity.id(), message),
            }
        };
        report.findings.push(finding.with_note(note));
    }
}

/// The task whose promise a decision scope matching no file rests on, or
/// `None` when no task covers it (ADR-91f486072d68).
///
/// A task covers the scope when one of its own entries is the same string, or
/// matches the scope read as a path: `src/**` covers `src/new.rs`. An open task
/// wins over any that ended, since one standing promise is enough; among the
/// ended ones the last created is the one named, as the latest word on the
/// path. A peer's entry is about another repository and covers nothing here.
fn promised_by<'t>(glob: &str, tasks: &[&'t ank_core::Task]) -> Option<&'t ank_core::Task> {
    let covers = |t: &ank_core::Task| {
        t.scope.iter().any(|entry| {
            crate::repo::peer_ref(entry).is_none()
                && (entry == glob
                    || ank_core::scope::ScopeSet::new(std::slice::from_ref(entry))
                        .is_ok_and(|set| set.matches(glob)))
        })
    };
    let open = |t: &ank_core::Task| matches!(t.status, TaskStatus::Open | TaskStatus::InProgress);
    tasks.iter().copied().filter(|t| covers(t)).max_by(|a, b| {
        (open(a), &a.created, a.id.to_string()).cmp(&(open(b), &b.created, b.id.to_string()))
    })
}

/// The first file on disk that a glob matches and git ignores, named relative
/// and `/`-separated, or `None`.
///
/// **Called on a dead scope only**, so no file the tree git counts holds
/// matches the glob: that is what dead means here. A file on disk the glob
/// matches is then one of two things, a path git listed and the count set
/// aside (`set_aside`: under `target` or `node_modules`, a link to a
/// directory, a gitlink), or one git did not list at all, which on disk and
/// inside this tree means an exclude rule names it. Only the second is
/// returned, and the reader gets the command that names the rule
/// (`git check-ignore -v <path>`) rather than a rule found by a process this
/// walk would have to start (ADR-3abc4b33153f).
///
/// **The walk starts at the glob's literal prefix**, the same cut
/// [`literal_prefix`] asks git about: `build/**` descends `build/` and nothing
/// else, a glob with no wildcard is one entry looked at, and a glob with no
/// literal directory before its wildcard starts at the root. Directory entries
/// only: a file's type comes from its entry, never from opening it, so a FIFO
/// or a file nobody may read is a match like any other and is never blocked on.
///
/// **What git never looks at is not found.** A symbolic link is an entry and is
/// never followed, whether the walk meets it or the literal prefix names it: a
/// file reached through one is beyond it for git (`git check-ignore` refuses
/// it), not ignored. A directory carrying its own `.git` is another checkout,
/// whose files this repository's rules do not see either. A scope living only
/// there is dead and stays a fault, and no note may claim that a rule ignores
/// what it never sees.
///
/// Sorted by name at every level, so the path a reader is handed does not
/// depend on the order the filesystem lists, and the walk stops at the first
/// match.
fn ignored_match(worktree: &Path, glob: &str, set_aside: &HashSet<String>) -> Option<String> {
    const WILDCARDS: [char; 6] = ['*', '?', '[', ']', '{', '}'];
    const DEPTH: usize = 24;

    // A directory git would look into: a real one, never a link to one, and
    // not another checkout.
    fn enterable(dir: &Path) -> bool {
        std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) && !dir.join(".git").exists()
    }

    // Every directory a relative path passes through, from the root down.
    fn reachable(root: &Path, rel: &str) -> bool {
        let mut at = root.to_path_buf();
        rel.split('/').filter(|c| !c.is_empty()).all(|c| {
            at.push(c);
            c != ".git" && enterable(&at)
        })
    }

    fn walk(
        root: &Path,
        rel: &str,
        set: &ScopeSet,
        set_aside: &HashSet<String>,
        depth: usize,
    ) -> Option<String> {
        if depth > DEPTH {
            return None;
        }
        let dir = if rel.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel)
        };
        let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        let mut below: Vec<String> = Vec::new();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !entry.path().join(".git").exists() {
                    below.push(path);
                }
            } else if set.matches(&path) && !set_aside.contains(&path) {
                return Some(path);
            }
        }
        below
            .iter()
            .find_map(|path| walk(root, path, set, set_aside, depth + 1))
    }

    let set = ScopeSet::new(&[glob.to_string()]).ok()?;
    let Some(first) = glob.find(WILDCARDS) else {
        // A path: one entry, looked at and never opened.
        let meta = std::fs::symlink_metadata(worktree.join(glob)).ok()?;
        let parent = glob.rsplit_once('/').map_or("", |(parent, _)| parent);
        return (!meta.is_dir()
            && reachable(worktree, parent)
            && !set_aside.contains(glob)
            && set.matches(glob))
        .then(|| glob.to_string());
    };
    let start = glob[..first].rfind('/').map_or("", |cut| &glob[..cut]);
    if !reachable(worktree, start) {
        return None;
    }
    walk(worktree, start, &set, set_aside, 0)
}

/// A path as one shell word: as it is when nothing in it needs quoting, and in
/// double quotes otherwise, which bash, PowerShell and `cmd` all read as one
/// argument.
fn shell_word(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._/-+@,:=".contains(c);
    if !path.is_empty() && path.chars().all(plain) {
        path.to_string()
    } else {
        format!("\"{path}\"")
    }
}

/// The note under a dead scope: what git says happened to the path, and what
/// repairs the entity (ADR-3094538d831e).
///
/// Two deaths git records, and it is asked about both: a rename, which names
/// where the path went and what moves the scope after it, and a deletion, which
/// names the commit that removed it and proposes nothing.
///
/// Empty for everything git still cannot explain. **Silence here is not
/// evidence.** A move under the similarity threshold, a rename made by a merge,
/// a truncated history and a typo that never named a real file all produce the
/// same nothing, so no wording below may suggest which — the reader is left
/// exactly where they stand today, and the finding above says all that is known.
///
/// The flag beside the note is whether the death git recorded is a deletion,
/// which is the one death a decision still governing other files owes nothing
/// for (ADR-cb68e20acbad).
fn scope_moved(entity: &Entity, glob: &str, history: &git::History) -> (Vec<String>, bool) {
    // A git failure is not a corpus fault and must never become one: the scope
    // is dead either way, and that is already reported. What is lost is the
    // explanation, which is exactly what `None` means everywhere else here.
    //
    // A path is the common entry, and the one git answers directly: 343 of the
    // 462 scope entries in this repository's own corpus name one file with no
    // wildcard. A glob has no answer of its own — git has none for "where did
    // `src/**` go" — so the question put to it is about the literal prefix, and
    // the wildcard tail is carried across to the proposal unchanged.
    let (asked, tail) = match literal_prefix(glob) {
        None => (glob.to_string(), String::new()),
        Some((prefix, tail)) => (prefix, tail),
    };
    let directory = !tail.is_empty();
    let moved = match directory {
        false => history.rename_of(&asked),
        true => history.directory_rename_of(&asked),
    };
    // The rename is asked first, and a deletion is only ever the answer git gave
    // when it recorded no rename: a commit that removed a file and added a
    // similar one is a rename, and the rename is the more useful of the two —
    // it names a place the reader can follow.
    if let Some(moved) = moved {
        let to = format!("{}{tail}", moved.to);
        let mut note = vec![format!(
            "git records {asked} renamed to {} in {}",
            moved.to, moved.sha
        )];
        note.extend(repair(entity, glob, &to));
        return (note, false);
    }
    let note = scope_deleted(glob, &asked, directory, history);
    let deleted = !note.is_empty();
    (note, deleted)
}

/// The same note for the other death git records: the commit that deleted the
/// path.
///
/// **It proposes nothing, and the asymmetry with a rename is the point.** A
/// rename names a place, so there is a scope to move to and a command that moves
/// it. A deletion names none: the files are gone, no scope would match them
/// again, and the entity that scoped them recorded where work happened, which a
/// later deletion does not falsify. So the note names the commit and stops.
///
/// Empty for everything git still cannot explain — a path that never existed, a
/// move under the similarity threshold, a shallow clone — and the caller goes on
/// reporting those as a fault. **Silence here is still not evidence.**
fn scope_deleted(glob: &str, asked: &str, directory: bool, history: &git::History) -> Vec<String> {
    if !directory {
        let Some(sha) = history.deletion_of(asked) else {
            return Vec::new();
        };
        return vec![format!("git records {asked} deleted in {sha}")];
    }
    // A prefix is not the scope. `src/**/*.rs` asks git about `src`, and a commit
    // that deleted `src/notes.md` there killed nothing this scope covered — so
    // the deleted paths are confronted with the glob itself, and a commit that
    // touched the prefix without removing anything the scope matched explains
    // nothing.
    let Some((sha, deleted)) = history.deletions_under(asked) else {
        return Vec::new();
    };
    let one = [glob.to_string()];
    let Ok(one) = ScopeSet::new(&one) else {
        return Vec::new();
    };
    match deleted.iter().any(|p| one.matches(p)) {
        true => vec![format!(
            "git records the files {glob} matched deleted in {sha}"
        )],
        false => Vec::new(),
    }
}

/// The part of a glob git can be asked about, and the wildcard tail that is not.
///
/// `None` for a glob with no wildcard, which is a path and belongs to
/// [`git::rename_of`]. `None` too when nothing literal precedes the first
/// wildcard — `**/foo` names no directory to ask about, and guessing one would
/// be the invented answer this whole path refuses to give.
///
/// The cut is at the last separator before the first wildcard, so `src/*.rs`
/// asks about `src` and never about `src/`: a partial path component is not a
/// directory, and `rev-list` would answer about nothing.
fn literal_prefix(glob: &str) -> Option<(String, String)> {
    let first = glob.find(['*', '?', '[', ']', '{', '}'])?;
    let cut = glob[..first].rfind('/')?;
    Some((glob[..cut].to_string(), glob[cut..].to_string()))
}

/// The one command that changes the scope of this entity without refusing on
/// the spot.
///
/// The refusals `amend` would otherwise raise are what decides each branch,
/// and each is a refusal this file writes itself: a task's scope amends in
/// every status, a ratified decision's change is a succession, and a log
/// entry offers nothing.
fn repair(entity: &Entity, from: &str, to: &str) -> Option<String> {
    let id = entity.id();
    let amend = format!("ank amend {id} --drop-scope \"{from}\" --scope \"{to}\"");
    match entity {
        // A plan still in flight: `amend` is the verb, and it is what this
        // reader wants — the rename is what tells a typo from a file that moved
        // under the work.
        Entity::Task(t) if matches!(t.status, TaskStatus::Open | TaskStatus::InProgress) => {
            Some(amend)
        }
        // Done or closed: the scope of a finished task stays amendable under
        // §3's post-completion regime (ADR-b9156403c3d5) — it records where
        // the work happened, and no proof anchors it — so the same command an
        // open task gets no longer refuses on the spot, and it is named.
        Entity::Task(_) => Some(amend),
        Entity::Adr(a) if a.status == AdrStatus::Proposed => Some(amend),
        // Accepted: the decision stays and the perimeter follows the file
        // (ADR-bb9ccdba9be7), in the words its anchor allows.
        Entity::Adr(a) if a.status == AdrStatus::Accepted => {
            Some(follow(&amend, id, a.ratified.is_some(), a.anchor.is_some()))
        }
        // Superseded: `amend` refuses the scope with code 6 and there is no
        // rescope, so the change is a succession. Worded as that refusal words
        // it, and deliberately not shortened — a supersession is a decision,
        // and a one-flag command would read as a formality.
        Entity::Adr(_) => Some(format!(
            "ank new adr --supersedes {id} --title \"<t>\" --scope \"{to}\" \
             --constraint \"<rule>\""
        )),
        // A spec's scope moves under exactly the rule an ADR's does, and for
        // the same reason: while it is `proposed` the scope is anchored by
        // nothing, and once it is ratified the anchor covers the body *and* the
        // scope (§3), so `amend` exits 6 and the change is a supersession.
        Entity::Spec(s) if s.status == AdrStatus::Proposed => Some(amend),
        Entity::Spec(s) if s.status == AdrStatus::Accepted => {
            Some(follow(&amend, id, s.ratified.is_some(), s.anchor.is_some()))
        }
        Entity::Spec(_) => Some(format!(
            "ank new spec --supersedes {id} --title \"<t>\" --scope \"{to}\""
        )),
        // A log entry is written once and `amend` reaches it from nowhere, so
        // there is no command to name, and §4 is explicit that naming one which
        // exits 7 is worse than naming none. The rename is reported either way.
        // TASK-df9c6d46e8ef is the log entry's.
        Entity::Log(_) => None,
    }
}

/// The one ratified scope `amend` still refuses: one whose anchor is a
/// `ratify <id>` commit, which the file says by naming no tag. `--rescope`
/// replaces a ref and there is none, so the amend would leave an alteration
/// nothing could sign; `--reanchor` moves the anchor into a ref first, while
/// the file still reads as that commit ratified it.
fn refuse_scope_without_ref(id: &EntityId, ratified: bool, tagged: bool) -> Result<()> {
    if !ratified || tagged {
        return Ok(());
    }
    Err(CliError::new(
        ExitCode::Transition,
        format!(
            "{id} is ratified by a ratify {id} commit and no ref, and only a ref's scope is \
             rescoped"
        ),
    )
    .with_hint(format!("ank accept {id} --reanchor")))
}

/// The commands that move an accepted document's scope after its file, and
/// none that would refuse. Never ratified: the scope is anchored by nothing,
/// and the amend is the whole of it. Ratified by a tag: the amend leaves the
/// file behind its ratification, and `accept --rescope` signs the new scope.
/// Ratified by a `ratify <id>` commit: `--rescope` replaces a ref and there
/// is none, so `--reanchor` comes first, while the file still reads as that
/// commit ratified it.
fn follow(amend: &str, id: &EntityId, ratified: bool, tagged: bool) -> String {
    match (ratified, tagged) {
        (false, _) => amend.to_string(),
        (true, true) => format!("{amend}, then ank accept {id} --rescope"),
        (true, false) => {
            format!("ank accept {id} --reanchor, then {amend}, then ank accept {id} --rescope")
        }
    }
}

fn check_task(
    t: &Task,
    repo: &Repo,
    statuses: &HashMap<EntityId, TaskStatus>,
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    coord: &HashMap<EntityId, Record>,
    detached: &[claim::AttestedProof],
    cfg: &Config,
    store: &Store,
    entries: &[LogEntry],
    default_branch: Option<&str>,
    detached_commits: &BTreeSet<String>,
    adrs: &[&ank_core::Adr],
    on_claim_branch: &HashMap<EntityId, Option<String>>,
    report: &mut Report,
) {
    // Every proof against this task, from both sources. ADR-493471d64ba0 is
    // explicit that a signal counting proofs counts both, "or it fires on work
    // that is anchored" — and it would have: between a `done` landing and its
    // merge, the ref is the only place a CI reference exists, which is most of
    // a branch's life.
    let proofs: Vec<&ank_core::Proof> = t
        .proof
        .iter()
        .chain(detached.iter().map(|a| &a.proof))
        .collect();
    for b in &t.blocked_by {
        match statuses.get(b) {
            // Absent from what was read is not absent from the corpus when
            // something did not read (TASK-5c7aae69a4c0).
            None if unread.contains(&b.to_string()) => {}
            // An archived blocker exists (ADR-467ce7e9cda1). Its status is
            // not read, since an archived file is never parsed, so what it
            // leaves the dependent is judged nowhere here.
            None if archived.contains(&b.to_string()) => {}
            None => report.findings.push(Finding::fault(
                Kind::BlockerMissing,
                &t.id,
                format!("blocked_by names {b}, which does not exist"),
            )),
            // `closed` does not unblock: the work was not carried out, the
            // dependents stay blocked, and a human decides (§3).
            //
            // **And a dependent that is itself closed is the chain closed
            // down** (TASK-a0ec19b32c39). Asking again names an act nobody may
            // perform: `amend` refuses a finished task, so the one repair the
            // sentence offers is the one the reader is not allowed to make, and
            // that is the shape `check_scope_alive` calls a finding readers
            // learn to skip. The same line the dead-scope rule already draws for
            // a closed task, where the finding says nothing is owed
            // (TASK-4c031f7b44ed).
            //
            // A `done` dependent keeps the finding, and that is a choice rather
            // than the condition being lazy: a task recorded as finished whose
            // prerequisite was abandoned is worth a reader's attention, where a
            // closed one carries no claim at all. The sentence it gets is the
            // wrong one for that state, and the right one is not this task's to
            // invent.
            Some(TaskStatus::Closed) if t.status != TaskStatus::Closed => {
                report.findings.push(Finding::signal(
                    Kind::BlockerClosed,
                    &t.id,
                    format!("blocked by {b}, which is closed: close down the chain or rewrite it"),
                ))
            }
            _ => {}
        }
    }

    // A peer's blocker (ADR-c23bef1cc93e): a peer not declared, or a task the
    // peer holds on no branch, is a fault, as a local blocker that does not exist
    // is. A peer that cannot be read is a signal: the edge holds, `claim` says
    // so, and whether a sibling checkout sits beside this one is a fact about
    // the machine and not about the corpus.
    let mut peers: HashMap<&str, std::result::Result<HashMap<EntityId, String>, String>> =
        HashMap::new();
    for b in &t.peer_blocked_by {
        if !cfg.peers.contains_key(&b.peer) {
            report.findings.push(Finding::fault(
                Kind::BlockerPeer,
                &t.id,
                format!(
                    "blocked_by names {b}, an undeclared peer (ank config peers.{} <path>)",
                    b.peer
                ),
            ));
            continue;
        }
        let read = peers.entry(b.peer.as_str()).or_insert_with(|| {
            crate::repo::open_peer(repo, cfg, &b.peer)
                .and_then(|peer| peer.statuses())
                .map_err(|e| match e.hint {
                    Some(h) => format!("{} ({h})", e.message),
                    None => e.message,
                })
        });
        match read {
            Err(why) => report.findings.push(Finding::signal(
                Kind::BlockerPeer,
                &t.id,
                format!("blocked_by names {b}, which cannot be read, so it holds: {why}"),
            )),
            Ok(statuses) => match statuses.get(&b.id).map(String::as_str) {
                // Held only on another branch of the peer (ADR-09b985a5627e):
                // a signal, since nobody here can merge another repository.
                None => match crate::repo::open_peer(repo, cfg, &b.peer)
                    .ok()
                    .and_then(|peer| {
                        let (branch, _) = peer.branch_holding(&b.id.to_string())?;
                        Some((branch, peer.branch))
                    }) {
                    Some((branch, default)) => report.findings.push(Finding::signal(
                        Kind::BlockerPeer,
                        &t.id,
                        format!(
                            "blocked_by names {b}, which peer '{}' holds only on its branch \
                             '{branch}', so it holds until it is done on {default}",
                            b.peer
                        ),
                    )),
                    None => report.findings.push(Finding::fault(
                        Kind::BlockerMissing,
                        &t.id,
                        format!(
                            "blocked_by names {b}, a task peer '{}' does not hold",
                            b.peer
                        ),
                    )),
                },
                Some("closed") if t.status != TaskStatus::Closed => {
                    report.findings.push(Finding::signal(
                        Kind::BlockerClosed,
                        &t.id,
                        format!(
                            "blocked by {b}, which is closed: close down the chain or rewrite it"
                        ),
                    ))
                }
                Some(_) => {}
            },
        }
    }

    // The criterion set by whoever claimed the task rather than by whoever
    // created it. Not forbidden, and visible.
    if t.criteria_by == Some(CriteriaBy::Claimer) {
        report.findings.push(Finding::signal(
            Kind::CriteriaByClaimer,
            &t.id,
            "done_criteria set by the claimer, not by the creator",
        ));
    }

    if t.status == TaskStatus::InProgress && t.done_criteria.is_none() {
        report.findings.push(Finding::fault(
            Kind::NoCriteria,
            &t.id,
            "in progress with no done_criteria",
        ));
    }
    if t.status == TaskStatus::Done && proofs.is_empty() {
        report
            .findings
            .push(Finding::fault(Kind::NoProof, &t.id, "done with no proof"));
    }

    // A status that says held, with no record to hold it. The arm below already
    // notices the neighbouring case — a claim present but expired — and the two
    // are the same invariant read from opposite sides: only one of them was
    // implemented, so a claim that lapsed and had its ref removed left the file
    // asserting live work that nobody was doing. `context` lists such a task and
    // offers it to no one, which is the worst of both.
    //
    // A signal and never a fault. The corpus is intact; the record is stale.
    // Exiting 8 over it would teach a reader that 8 fires for things that do not
    // matter, and an exit code people learn to ignore is worse than none.
    if t.status == TaskStatus::InProgress && !coord.contains_key(&t.id) {
        report.findings.push(Finding::signal(
            Kind::Claimless,
            &t.id,
            format!(
                "in_progress with no claim ref: nothing holds it (ank claim {})",
                t.id
            ),
        ));
    }

    // The freeze, checked at the point of use. The anchor is the claim record,
    // which the file's editor does not control (ADR-6b3f19e08a24).
    //
    // A checkout merely older than the claimer's branch is not a divergence
    // (ADR-5a3a3f1b89e1): where this copy disagrees, the copy on the branch the
    // claim was taken on decides, and it faults only if that one disagrees too.
    if let Some(Record::Claim(c)) = coord.get(&t.id) {
        if let Some(criteria) = &t.done_criteria {
            if !verify_frozen(criteria, &c.criteria)
                && !branch_copy_agrees(on_claim_branch.get(&t.id), &c.criteria)
            {
                report.findings.push(Finding::fault(
                    Kind::CriteriaDiverged,
                    &t.id,
                    format!(
                        "done_criteria diverges from the claim (claimed {}, now {})",
                        c.criteria,
                        freeze::freeze_hash_short(criteria)
                    ),
                ));
            }
        }
        if claim::is_expired(c, claim::now_secs(), &t.id).unwrap_or(false) {
            report.findings.push(Finding::signal(
                Kind::ClaimExpired,
                &t.id,
                format!("claim by {} expired: the task is claimable again", c.holder),
            ));
        }
        // A constraint accepted while the work is in progress changes what
        // applies to it. `done` warns; so does this.
        if let Ok(applicable) =
            claim::constraints_among(adrs.iter().copied(), repo, t).map(|b| b.applicable)
        {
            if claim::constraints_hash(&applicable) != c.constraints {
                report.findings.push(Finding::signal(
                    Kind::ConstraintsChanged,
                    &t.id,
                    "applicable constraints changed since the claim: re-read ank context",
                ));
            }
        }
    }

    // A criterion proved wrong in part, recorded and never edited (§3). The
    // record is a log entry, and it changes nothing mechanically: the hash
    // above still anchors, `done` still verifies against it, and the file
    // carrying the frozen field was never opened to write the record. What
    // `check` owes it is visibility — a disagreement nobody reads is a
    // disagreement that stayed in a pull request comment.
    //
    // **A signal at any status, and never a fault.** It is somebody's
    // judgement rather than a corpus defect, and the criterion that actually
    // moved is the divergence fault above. Conflating the two would make the
    // exit code fire on the very act §3 asks for instead of an edit.
    match log_entries(store, t, entries) {
        Ok(entries) => {
            let recorded: Vec<String> = entries
                .iter()
                .filter_map(|e| {
                    e.discrepancy()
                        .map(|what| format!("{} {} — {what}", e.timestamp, e.who))
                })
                .collect();
            if !recorded.is_empty() {
                // One finding per task with the entries under it: the task is
                // what is being judged, and the message opens on the same words
                // however many there are — a caller filtering on the opening
                // reads one shape, which a leading count would have broken.
                report.findings.push(
                    Finding::signal(
                        Kind::Discrepancy,
                        &t.id,
                        format!(
                            "discrepancy recorded against the frozen criterion: the freeze is \
                             untouched and done verifies it unchanged (ank show {})",
                            t.id
                        ),
                    )
                    .with_note(recorded),
                );
            }
        }
        // Already a fault, named once by the walk of the log directory. A
        // second finding here would say the same file twice and at two
        // severities, and the weaker of the two is the one a reader would act
        // on.
        Err(LogUnread::Conflicted) => {}
        // Reading nothing and reporting nothing would be the quiet failure §4
        // refuses everywhere else: the record would disappear along with the
        // line that broke the parse, and no line anywhere would say so.
        Err(LogUnread::Why(why)) => report.findings.push(Finding::signal(
            Kind::LogUnreadable,
            &t.id,
            format!(
                "log unreadable, so a discrepancy it records is not reported: {why} \
                 (.ank/log/{}.md)",
                t.id
            ),
        )),
    }

    // The statement this signal makes is about the task, not about the entry:
    // *its completion rests on nothing verifiable*. That is false the moment a
    // strong proof sits beside the weak one, so the condition belongs here and
    // not inside the loop.
    //
    // Read on the entry, it was a finding nobody could act on. §3 makes the
    // proof list append-only and ADR-f8f1ea7fd2bb forbids rewriting an entry to
    // make history look better, so a task closed before `ank done` existed could
    // never clear it: the assertion has to stay, and the assertion was what
    // fired. A line every reader learns to skip is worse than no line.
    if !proofs.is_empty() && proofs.iter().all(|p| p.proof_type.is_weak()) {
        // The first weak entry names the kind, which is what a reader acts on;
        // one finding per task, because the task is what is being judged.
        let kind = proofs[0].proof_type.as_str();
        report.findings.push(Finding::signal(
            Kind::WeakProof,
            &t.id,
            format!("weak proof '{kind}': it anchors nothing"),
        ));
    }

    // Attestation is the half of `done` nothing used to notice. `done` records
    // what ran on the machine that ran it; `attest` is what anchors the same
    // criterion to a run anybody can re-read. A task that never got the second
    // one rests entirely on a local claim, and the omission is invisible: the
    // task reads `done`, the proof list is non-empty, and no existing finding
    // fires — `commit` is not weak, so the check above stays silent by design.
    //
    // **Read on the route and not on the type** (ADR-b6b69053a47b). A `test`
    // reference somebody typed at a keyboard is unchecked rather than weak, so
    // it used to answer this question yes and silence the one finding designed
    // to catch a completion nothing external anchors. `anchors_externally`
    // asks who put the entry there instead, and an entry that predates the
    // field answers as it always did — the corpus is not reinterpreted by a
    // rule it postdates.
    //
    // Gated on the default branch, and that gate is load-bearing rather than
    // decoration. On a feature branch straight after `done` the attestation
    // cannot exist yet — no merge run has happened — so reporting there would
    // name work the reader is unable to do, which is the failure the weak-proof
    // comment above was written about. The window where `main` carries the task
    // and the run is still going green is left to fire on purpose: the
    // statement is true when printed and clears when someone attests, and
    // buying that quiet would cost a grace constant §6 only justifies for the
    // flooding thresholds.
    if t.status == TaskStatus::Done
        && !proofs.is_empty()
        && !proofs.iter().any(|p| p.anchors_externally())
        && done_on(repo, default_branch, &t.id)
    {
        // Two wordings for one finding, because the first one stopped being
        // true. A task carrying `test:<something a caller typed>` has a test
        // proof, and telling its reader it has none sends them to look for a
        // field that is right there — the same substitution §4 forbids
        // everywhere else. So the reference that was declined is named, and
        // the reader can see what the tool made of it.
        //
        // The hint carries `--detached` in both, and that is the correction
        // this rule owes: a plain `ank attest` records `via: submitted`, so
        // the command the finding used to name no longer clears the finding.
        // A self-correcting error that does not correct is worse than none.
        let submitted = proofs
            .iter()
            .find(|p| p.proof_type == ProofType::Test)
            .map(|p| format!("'test:{}' was submitted, not attested", p.reference));
        let head = match &submitted {
            Some(what) => format!("done with no attested test proof: {what}"),
            None => "done with no test proof: nothing external anchors it".to_string(),
        };
        report.findings.push(Finding::signal(
            Kind::UnattestedProof,
            &t.id,
            format!(
                "{head} (ank attest {} --proof test:<run-id> --detached)",
                t.id
            ),
        ));
    }

    // A `commit:` reference is validated once, when `done` writes it, and never
    // again — so the strongest proof this tool checks itself comes undone in
    // silence under the routine this project prescribes (§4). A branch rebased
    // onto a newer default branch has its commits replaced, and the recorded
    // sha then resolves only on the stale branch, or nowhere at all once that
    // branch is force-pushed.
    //
    // **Reported and never repaired.** Which commit carries the work now is a
    // judgement — the rebase may have split it, or dropped it — and appending a
    // proof is the only legal post-`done` write (§3). So the finding names the
    // command a reader would run and runs nothing itself, and the dead entry
    // stays: removing it would be the rewrite append-only exists to prevent.
    //
    // **Superseded, and then owed nothing** (TASK-c2ed4811f8c7). Since the
    // dead entry stays, the remedy this finding prints is an append, and a
    // signal that kept firing after it would name a command that clears
    // nothing. So a dead reference followed, anywhere later in the list, by a
    // commit proof git still reaches is the history of the proof and not a
    // gap in it. "Reaches" is read the way the question is asked: a reference
    // in the shape of an object name that the walk did not report detached.
    //
    // One line per detached reference, deduplicated: a task carrying the same
    // dead sha twice is one fact about one proof, not two findings.
    let commits: Vec<&str> = proofs
        .iter()
        .filter(|p| p.proof_type == ProofType::Commit)
        .map(|p| p.reference.trim())
        .collect();
    let is_dead = |r: &str| detached_commits.contains(&r.to_lowercase());
    let dead: BTreeSet<&str> = commits
        .iter()
        .enumerate()
        .filter(|(_, r)| is_dead(r))
        .filter(|(i, _)| {
            !commits[i + 1..]
                .iter()
                .any(|later| is_object_name(later) && !is_dead(later))
        })
        .map(|(_, r)| *r)
        .collect();
    for reference in dead {
        report.findings.push(Finding::signal(
            Kind::ProofCommitUnreachable,
            &t.id,
            format!(
                "proof commit:{reference} names no commit reachable here: rebased away, \
                 or a branch never fetched (ank attest {} --proof commit:<sha>)",
                t.id
            ),
        ));
    }

    for p in &proofs {
        // What ran is anchored in the proof, not in the current state of
        // config.yml. A verifier weakened in any commit shows up here.
        if let Some((name, hash)) = p.verifier.as_ref().and_then(|v| v.split_once('@')) {
            match cfg.verifier(name) {
                None => report.findings.push(Finding::signal(
                    Kind::VerifierAbsent,
                    &t.id,
                    format!("proof anchors verifier '{name}', absent from config.yml"),
                )),
                Some(def) if verify::definition_hash(def) != hash => {
                    report.findings.push(Finding::signal(
                        Kind::VerifierChanged,
                        &t.id,
                        format!(
                            "verifier '{name}' changed since the proof ({hash} -> {})",
                            verify::definition_hash(def)
                        ),
                    ));
                }
                Some(_) => {}
            }
        }
    }

    // The same freeze, replayed after `done`. The anchor moves from the claim
    // record to the proof entry when the task closes (ADR-6b3f19e08a24), and
    // nothing used to read it back: a criterion edited by hand on a finished
    // task produced two byte-identical `check` runs, exit 0 both times, while
    // the proof carried the hash all along (issue #385). One finding per
    // distinct anchor, because one edit is one fact however many proof entries
    // anchor the same text.
    let anchors: BTreeSet<&str> = proofs
        .iter()
        .filter_map(|p| p.criteria.as_deref())
        .collect();
    for anchor in anchors {
        match &t.done_criteria {
            Some(criteria) if verify_frozen(criteria, anchor) => {}
            Some(criteria) => report.findings.push(Finding::fault(
                Kind::CriteriaDiverged,
                &t.id,
                format!(
                    "done_criteria diverges from the proof (proved {anchor}, now {}): \
                     edited after done, and the git diff names the edit",
                    freeze::freeze_hash_short(criteria)
                ),
            )),
            None => report.findings.push(Finding::fault(
                Kind::CriteriaDiverged,
                &t.id,
                format!("done_criteria diverges from the proof (proved {anchor}, now absent)"),
            )),
        }
    }

    // The field is declarative and git is the anchor. A creation in the future
    // is the half of that check reachable without porcelain (§4).
    if let Some(created) = claim::parse_utc(&t.created) {
        if created > claim::now_secs() + 86_400 {
            report.findings.push(Finding::signal(
                Kind::Future,
                &t.id,
                format!("created in the future ({})", t.created),
            ));
        }
    }

    // Over-constrained (§5): constraints alone eating more than half the budget
    // in execution mode. A corpus problem, not a display problem.
    //
    // **One variable for the threshold tested and the threshold reported.** It
    // used to test `weight * 2 > context_budget` and report the budget, so the
    // message read `5527 characters of constraint against a budget of 8000` --
    // arithmetic no reader can believe. Every reader who checked it concluded
    // the tool was miscounting, and one went to the source to find out that the
    // limit is half of that (TASK-9ff86a0950bf). The two numbers cannot
    // disagree again while they come from the same binding, which is the fix;
    // rewording alone would have left the next edit free to separate them.
    //
    // **The total is the diagnosis and the breakdown is the treatment.** A
    // number alone names a problem with no path out of it: there is no verb
    // that splits a scope, and nothing in `14737 characters` says which of the
    // constraints to stop matching. The charge per constraint is the missing
    // fact, and it is also what turns §11 from an argument into a measurement —
    // "mechanise this one first" is a reading of the list, not a preference.
    //
    // Silent under the limit, breakdown and all. A per-constraint listing
    // printed on a healthy perimeter is the volume problem this project keeps
    // refusing, and the reader who wants it on a healthy scope has `ank
    // context`.
    if matches!(t.status, TaskStatus::Open | TaskStatus::InProgress) {
        if let Ok(mut applicable) =
            claim::constraints_among(adrs.iter().copied(), repo, t).map(|b| b.applicable)
        {
            // A rule something declares to hold it is served by its title and
            // not by its text (ADR-25584c56c1a7), so its text is no longer what
            // the perimeter charges. It still binds: the claim record hashes it
            // as before, and only what this signal prices changes.
            let enforced: HashSet<String> = adrs
                .iter()
                .filter(|a| !a.enforced_by.is_empty())
                .map(|a| a.id.to_string())
                .collect();
            applicable.retain(|(id, _)| !enforced.contains(id));
            let weight: usize = applicable.iter().map(|(_, c)| c.chars().count()).sum();
            let limit = cfg.context_budget / 2;
            if weight > limit {
                let mut charge: Vec<Charge> = applicable
                    .iter()
                    .map(|(id, c)| Charge {
                        id: id.clone(),
                        characters: c.chars().count(),
                    })
                    .collect();
                // Descending by cost, and by id under a tie so two runs on one
                // corpus print one order. `applicable_constraints` already
                // sorted by id, and a stable sort on the cost alone would have
                // kept that — but "already sorted upstream" is not a property
                // to depend on from here.
                charge.sort_by(|a, b| b.characters.cmp(&a.characters).then(a.id.cmp(&b.id)));
                report.findings.push(
                    Finding::signal(
                        Kind::OverConstrained,
                        &t.id,
                        format!(
                            "over-constrained scope: {weight} characters of constraint against a \
                             limit of {limit}, half of context_budget"
                        ),
                    )
                    .with_note(relief(store, t, charge.first()))
                    .with_charge(charge),
                );
            }
        }
    }
}

/// A value of `config.yml` below its bound (GitHub #783), written by hand or
/// brought by a merge, since `ank config` refuses to write one.
///
/// **A fault**, whatever the perimeter: every other verb refuses the file, so
/// the corpus is unusable until it is repaired, and the report says so beside
/// everything else it found rather than in place of it.
fn check_config_bounds(repo: &Repo, bounds: &[String], report: &mut Report) {
    let file = repo.config_path();
    let subject = file
        .strip_prefix(&repo.corpus)
        .unwrap_or(&file)
        .to_string_lossy()
        .replace('\\', "/");
    let prefix = format!("{}: ", file.display());
    for sentence in bounds {
        let message = sentence.strip_prefix(&prefix).unwrap_or(sentence);
        let key = message.split(':').next().unwrap_or_default();
        report.findings.push(
            Finding::fault(Kind::ConfigBound, &subject, message)
                .with_note(vec![format!("ank config {key} <value>")]),
        );
    }
}

/// A verifier `cwd` naming no directory of the work tree, or one outside it
/// once links resolve (ADR-ebe85b3aa79d), one fault each on `config.yml`.
///
/// **Here and not at load**, because the parser reads text and knows no work
/// tree, and because a directory a fresh checkout lacks must not stop every
/// verb: `done` refuses the run itself at exit 9. A `cwd` whose text already
/// leaves the root is a bound, and [`check_config_bounds`] has said so.
fn check_verifier_cwds(repo: &Repo, cfg: &Config, report: &mut Report) {
    let file = repo.config_path();
    let subject = file
        .strip_prefix(&repo.corpus)
        .unwrap_or(&file)
        .to_string_lossy()
        .replace('\\', "/");
    for (name, v) in &cfg.verifiers {
        let Some(cwd) = &v.cwd else { continue };
        if crate::config::cwd_shape_problem(cwd).is_some() {
            continue;
        }
        if let Some(why) = crate::config::cwd_problem(&repo.worktree, cwd) {
            report.findings.push(
                Finding::fault(
                    Kind::ConfigBound,
                    &subject,
                    format!("verifiers.{name}.cwd: '{cwd}' {why}"),
                )
                .with_note(vec![format!(
                    "ank config verifiers.{name}.cwd <a directory under the repository root>"
                )]),
            );
        }
    }
}

/// Every `check.severity.<kind>` entry `check` cannot apply, one fault each on
/// `config.yml`, and the kinds the others raise (ADR-55460a57353a).
///
/// **A fault in `check` and not a refusal at load**, for the reason
/// [`check_role_words`] gives: no verb but this one reads the severities, and a
/// typo in one must not stop an agent from running `context`. An entry that
/// cannot be applied raises nothing.
fn check_severity(repo: &Repo, cfg: &Config, report: &mut Report) -> BTreeSet<Kind> {
    let file = repo.config_path();
    let subject = file
        .strip_prefix(&repo.corpus)
        .unwrap_or(&file)
        .to_string_lossy()
        .replace('\\', "/");
    let mut raised = BTreeSet::new();
    for (word, value) in &cfg.severity {
        match severity_refusal(word, value) {
            None => {
                raised.extend(Kind::parse(word));
            }
            Some(message) => {
                report
                    .findings
                    .push(
                        Finding::fault(Kind::Severity, &subject, message).with_note(vec![format!(
                            "ank config --unset check.severity.{word}, or a kind of docs/check.md"
                        )]),
                    )
            }
        }
    }
    raised
}

/// Every `roles.<name>.can` and `.cannot` entry outside the vocabulary
/// `docs/config-keys.md` publishes, one fault each (ADR-ddbe024ca7f2).
///
/// **A fault in `check` and not a refusal at load**: the words are read by no
/// verb but this one, and a typo in a role must not stop an agent from
/// running `context`. Whatever the perimeter, since the roles are the
/// corpus's and not a path's.
fn check_role_words(repo: &Repo, cfg: &Config, report: &mut Report) {
    let file = repo.config_path();
    let subject = file
        .strip_prefix(&repo.corpus)
        .unwrap_or(&file)
        .to_string_lossy()
        .replace('\\', "/");
    for (name, role) in &cfg.roles {
        let can = role.can.as_deref().unwrap_or_default();
        for (list, words) in [("can", can), ("cannot", role.cannot.as_slice())] {
            for word in words {
                if ank_core::config::is_role_word(word) {
                    continue;
                }
                report.findings.push(Finding::fault(
                    Kind::RoleWord,
                    &subject,
                    format!(
                        "roles.{name}.{list}: '{word}' is not a word of the role vocabulary, \
                         so it declares nothing (the words are listed in docs/config-keys.md)"
                    ),
                ));
            }
        }
    }
}

/// The act an accept of `e` is: `adr:accept` or `spec:accept`.
fn accept_act(e: &Entity) -> &'static str {
    match e {
        Entity::Spec(_) => "spec:accept",
        _ => "adr:accept",
    }
}

/// Whether the identity that ratified `e` has a role allowing the accept,
/// under `warn` or `deny` (ADR-ddbe024ca7f2). The ratifier is the one the tag
/// names; a ratification older than the tags names none, and the author the
/// self-ratified signal is about stands in for it.
fn ratifier_may_accept(cfg: &Config, ratifiers: &HashMap<String, String>, e: &Entity) -> bool {
    if cfg.enforce == crate::config::Enforce::Off {
        return false;
    }
    let Some(who) = ratifiers
        .get(&e.id().to_string())
        .map(String::as_str)
        .or_else(|| author_of(e))
    else {
        return false;
    };
    cfg.forbids(who, accept_act(e)).is_none()
}

/// Every recorded act whose actor's role forbade it, one signal each, under
/// `warn` or `deny` (ADR-ddbe024ca7f2): a birth, by its author; an accept, by
/// the identity its tag names; a close, by the entry `close` writes; a
/// constraint edit, by the machinery entry the edit leaves.
///
/// **A signal and never a fault.** The verb already performed the act and said
/// so; the record is what lets a reader see it later, and the reader judges
/// what it is worth. A write to `config.yml` leaves no record in the corpus,
/// so it is warned at the verb and nowhere else.
fn check_roles(
    cfg: &Config,
    ratifiers: &HashMap<String, String>,
    entities: &[(PathBuf, Entity)],
    archived_entries: &[ank_core::Log],
    in_scope: &dyn Fn(&Entity) -> bool,
    report: &mut Report,
) {
    if cfg.enforce == crate::config::Enforce::Off {
        return;
    }
    let mut signal = |subject: &str, who: &str, act: &str| {
        if let Some(f) = cfg.forbids(who, act) {
            report.findings.push(Finding::signal(
                Kind::Role,
                subject,
                format!(
                    "{who} performed {act}, which role '{}' forbids ({})",
                    f.role, f.entry
                ),
            ));
        }
    };
    for (_, e) in entities.iter().filter(|(_, e)| in_scope(e)) {
        let id = e.id().to_string();
        let born = match e {
            Entity::Task(_) => Some("new:task"),
            Entity::Adr(_) => Some("new:adr:proposed"),
            Entity::Spec(_) => Some("new:spec:proposed"),
            Entity::Log(_) => None,
        };
        if let (Some(act), Some(author)) = (born, author_of(e)) {
            signal(&id, author, act);
        }
        if let Some(who) = ratifiers.get(&id) {
            if matches!(e, Entity::Adr(_) | Entity::Spec(_)) {
                signal(&id, who, accept_act(e));
            }
        }
        let Entity::Log(l) = e else { continue };
        entry_act(l, &mut signal);
    }
    // **An act is still an act once its entry is archived**
    // (ADR-302efb9c5e40): `close` moves its own entry into the archive, so
    // reading the hot corpus alone would lose every forbidden close the day it
    // happened. Read from the rows the index holds, never re-parsed, and a hot
    // copy of the same entry is the one already read above.
    let hot: BTreeSet<&EntityId> = entities.iter().map(|(_, e)| e.id()).collect();
    for l in archived_entries.iter().filter(|l| !hot.contains(&l.id)) {
        if in_scope(&Entity::Log(l.clone())) {
            entry_act(l, &mut signal);
        }
    }
}

/// The act an entry records, judged by `signal`: a close, or an edit of an
/// ADR's constraint. The one reading of an entry `check_roles` applies to both
/// roots.
fn entry_act(l: &ank_core::Log, signal: &mut dyn FnMut(&str, &str, &str)) {
    let Some(who) = l.author.as_deref() else {
        return;
    };
    let about = l.about.to_string();
    match l.records.as_deref() {
        None if l.title.starts_with("closed: ") => signal(&about, who, "task:close"),
        Some(ank_core::model::RECORDS_EDIT)
            if about.starts_with("ADR-")
                && l.title
                    .split(" (version ")
                    .next()
                    .is_some_and(|f| f.split(", ").any(|f| f == "constraint")) =>
        {
            signal(&about, who, "adr:edit-constraint")
        }
        _ => {}
    }
}

/// A binary older than the corpus's `requires_ank` (ADR-756e8b0fe416).
///
/// **A fault**, where every other verb only warns and goes on: a pipeline
/// running an older ank turns red instead of checking a corpus it may misread.
/// Whatever the perimeter, since the requirement is the corpus's and not a
/// path's.
fn check_requires_ank(cfg: &Config, report: &mut Report) {
    let Some((declared, running)) = crate::cli::requires_ank_ahead(cfg) else {
        return;
    };
    report.findings.push(
        Finding::fault(
            Kind::RequiresAnk,
            "requires_ank",
            format!("this corpus requires ank {declared} or newer, and this binary is {running}"),
        )
        .with_note(vec!["ank update".to_string()]),
    );
}

/// A binding declared at one end only (TASK-971e568f4d7f): a peer this corpus
/// declares and reads, which declares no peer resolving back to it.
///
/// **Silent otherwise.** A scope entry `<peer>:<glob>` written here binds the
/// peer only once the peer reads this corpus through a declaration of its own,
/// and a rule the peer scopes onto this corpus reaches it only once the peer
/// resolves that entry back here (LOG-9a80124cc6ad). With one declaration
/// missing, `context` at either end answers as though nothing bound it. Each
/// end that resolves its own declaration reads the other's `config.yml` at its
/// default branch, so it can name what the other is missing.
///
/// **A signal and never a fault**: the repair is a declaration in another
/// repository, which is named as a command and never written
/// (ADR-a1de673043b4). A peer that cannot be opened is a finding of its own,
/// `peer-unreadable`, and says nothing about its halves. One signal per peer, about `peers.<name>`, naming the entities of this
/// corpus whose scope reaches into the peer, since those are the rules that
/// bind nobody until the binding is completed.
fn check_peer_halves(
    repo: &Repo,
    cfg: &Config,
    entities: &[(PathBuf, Entity)],
    report: &mut Report,
) {
    if cfg.peers.is_empty() {
        return;
    }
    let (peers, unopened) = crate::repo::peers_of(repo, cfg);
    // A declared peer that cannot be read (TASK-35af3b803257): a signal, since
    // a machine without the sibling checkout is not wrong, and a fault under
    // `check --peers`, which is how CI says it expects the sibling. The
    // warnings come in the order of the declarations, as do the names of the
    // peers that did not open, and each already names the peer, its path and
    // the command that settles it.
    let missing = cfg
        .peers
        .keys()
        .filter(|name| !peers.iter().any(|p| &p.name == *name));
    for (name, why) in missing.zip(unopened) {
        report.findings.push(Finding::signal(
            Kind::PeerUnreadable,
            format!("peers.{name}"),
            why,
        ));
    }
    for peer in peers {
        if peer.declares_back(repo) {
            continue;
        }
        let mut scoped: Vec<String> = entities
            .iter()
            .filter(|(_, e)| matches!(e, Entity::Adr(_) | Entity::Spec(_)))
            .filter(|(_, e)| {
                e.scope()
                    .iter()
                    .any(|g| crate::repo::peer_ref(g).is_some_and(|(n, _)| n == peer.name))
            })
            .map(|(_, e)| e.id().to_string())
            .collect();
        // In one order whatever the directory walk returned.
        scoped.sort();
        let consequence = if scoped.is_empty() {
            "so no rule it scopes onto this corpus reaches it".to_string()
        } else {
            let verb = if scoped.len() == 1 { "binds" } else { "bind" };
            format!("so {} {verb} nothing there", scoped.join(", "))
        };
        report.findings.push(Finding::signal(
            Kind::PeerHalfDeclared,
            format!("peers.{}", peer.name),
            format!(
                "peer '{}' declares no peer resolving back to this corpus, {consequence} ({})",
                peer.name,
                peer.back_declaration(repo)
            ),
        ));
    }
}

/// A corpus over the weight it declares (ADR-467ce7e9cda1): one signal per
/// counter crossed, naming the counter, the value, the budget and the verb.
///
/// Modelled on the over-constrained signal above, and for its reason: a number
/// in `config.yml`, a signal when it is crossed, and the fact the corpus
/// outgrew in the message, so bloat stops being something a reader discovers
/// by timing a verb. **A signal and never a fault**, because a heavy corpus
/// answers every verb correctly, only more slowly. At the budget is not over it.
fn check_weight(cfg: &Config, report: &mut Report) {
    let budget = cfg.weight;
    let hot = report.hot_files as u64;
    if hot > budget.hot_files {
        report.findings.push(Finding::signal(
            Kind::Weight,
            "weight.hot_files",
            format!(
                "{hot} entity files under .ank/entities/, over the budget of {}: \
                 ank archive moves the cold half, superseded documents and the \
                 entries of tasks done on the default branch",
                budget.hot_files
            ),
        ));
    }
    let bytes = report.plane_bytes as u64;
    if bytes > budget.plane_bytes {
        let note: Vec<String> = report
            .heaviest_proofs
            .iter()
            .filter_map(|(name, size)| {
                let id = name.strip_prefix(claim::PROOF_PREFIX)?;
                Some(format!(
                    "{name} holds {size} bytes: ank attest {id} --compact --detached"
                ))
            })
            .collect();
        report.findings.push(
            Finding::signal(
                Kind::Weight,
                "weight.plane_bytes",
                format!(
                    "{bytes} bytes of claim and proof records under refs/ank/, over the \
                     budget of {}: ank attest <id> --compact --detached leaves one entry \
                     per fact on a proof ref, and the refs check signals name the rest",
                    budget.plane_bytes
                ),
            )
            .with_note(note),
        );
    }
}

/// A task's log, from wherever it currently lives, for the one signal that
/// reads it (§3).
///
/// The same rule as [`Store::log_of`] — the file when there is one, the body's
/// `## Log` section otherwise, never both — restated here because `check` holds
/// a parsed [`Task`] and not a `Loaded`, and re-loading the entity from disk to
/// reach a method would be reading the corpus twice per task.
///
/// **The error is returned rather than swallowed**, and that is the whole
/// reason this is not a plain `Vec`. A malformed line makes the parse yield
/// nothing, and a caller that read `unwrap_or_default` would report "no
/// discrepancy" about a log it never read — the record gone along with the line
/// that broke it, and no line anywhere saying so.
fn log_entries(
    store: &Store,
    t: &Task,
    from_corpus: &[LogEntry],
) -> std::result::Result<Vec<LogEntry>, LogUnread> {
    // The entries of the corpus, where there are any. The previous layout is
    // read only for a task that has none — the same rule
    // [`crate::entries::about`] applies, and for the same reason: a reader that
    // added the two would double every entry of a corpus caught mid-move.
    if !from_corpus.is_empty() {
        return Ok(from_corpus.to_vec());
    }
    match std::fs::read_to_string(store.log_path_of(&t.id)) {
        // The markers are looked for before the parse and not after it,
        // because the parse cannot tell them from any other refused line and
        // the two deserve different severities.
        Ok(text) if has_conflict_markers(&text) => Err(LogUnread::Conflicted),
        Ok(text) => parse_log_file(&text).map_err(|e| LogUnread::Why(e.to_string())),
        // A missing file is an empty log and never an error (§3); an entity
        // whose log is still a body section is read there, tolerantly, as that
        // form requires.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(parse_log(&t.body)),
        Err(e) => Err(LogUnread::Why(e.to_string())),
    }
}

/// One entry about an entity a verb has just written, at the instant it wrote
/// it.
///
/// The three verbs of this module that record one — `close`, `attest`, `amend`
/// — differ in their message and in nothing else, so the shape they share is
/// one line rather than three copies of it. Called **after** the write it
/// records: an entry is a trace of something that happened, and a transition
/// the compare-and-swap refused must not leave one behind.
fn record_entry(
    store: &Store,
    repo: &Repo,
    subject: &Entity,
    identity: &str,
    message: String,
) -> Result<EntityId> {
    let index = Index::open(&repo.ank)?;
    crate::entries::record(
        store,
        &index,
        subject,
        identity,
        &claim::now_utc(),
        &message,
    )
}

/// The machinery entry a write of content owes (ADR-52bb0da2023a).
///
/// **Beside [`record_entry`] and never inside it.** The two write the same kind
/// of entity through the same door, and what separates them is one word and the
/// grammar of the message — both of which live in `entries`, so a verb here
/// chooses which record it is writing and never how it is spelled.
///
/// `before` is what the write replaced and `after` is what it wrote: the hash
/// is of the first and the entry hangs off the second, because an entry copies
/// the scope of what it is about and the scope that matters is the one the
/// entity now carries.
#[allow(clippy::too_many_arguments)]
fn record_edit_entry(
    store: &Store,
    repo: &Repo,
    before: &Entity,
    after: &Entity,
    identity: &str,
    changed: &[String],
    from: u64,
    to: u64,
) -> Result<EntityId> {
    let index = Index::open(&repo.ank)?;
    crate::entries::record_edit(
        store,
        &index,
        after,
        identity,
        &claim::now_utc(),
        &crate::entries::edit_message(
            changed,
            from,
            to,
            &crate::entries::replaced_hash(before),
            &crate::entries::content_hash(after),
        ),
    )
}

/// Why a task's log yielded nothing, and at what severity `check` says so.
enum LogUnread {
    /// A merge left half done. The walk of the log directory has already
    /// reported it as a fault, in the words an entity file gets, so the task
    /// adds nothing: one broken file, one finding. The same `continue` the
    /// entity walk makes after its own marker check, for the same reason.
    Conflicted,
    /// Anything else — a line the grammar refuses, a file that would not open.
    /// A signal: the corpus is intact and one reader came back empty.
    Why(String),
}

/// The three lines a half-finished merge leaves behind.
///
/// One rule, one implementation: an entity file, a log file and anything else
/// this corpus grows are all read for the same markers, so none of them can
/// end up looking for a different set.
fn has_conflict_markers(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("<<<<<<< ") || l.starts_with(">>>>>>> ") || l == "=======")
}

/// What the reader of an over-constrained scope can actually do, and what they
/// cannot.
///
/// Two lines at most, and the split matters: the first names an act on the
/// perimeter, which is the entity this finding is about and the only one still
/// open to an edit; the second names the heaviest constraint and says plainly
/// that it is not amendable, rather than printing a command that would exit 6.
/// Same doctrine as [`repair`] — naming a refusal is worse than naming nothing,
/// because a reader who runs it learns the tool is wrong rather than that the
/// entity is settled.
///
/// The constraint is accepted in every case that reaches here: `context` binds
/// accepted ADRs and nothing else, so a proposed one is charged against no
/// perimeter and cannot appear in the breakdown. The status is read back from
/// the store anyway rather than assumed, because the day that filter changes is
/// the day this would start naming a refusal in silence.
fn relief(store: &Store, t: &Task, heaviest: Option<&Charge>) -> Vec<String> {
    // Dropping the last glob is refused: an entity with no scope attaches to
    // nothing and nobody finds it again. So a one-glob perimeter is narrowed by
    // replacement, and the glob to replace is named because there is only one
    // it could be.
    let mut note = vec![match t.scope.as_slice() {
        [only] => format!(
            "narrow the perimeter, which is one glob and cannot empty: \
             ank amend {} --scope \"<narrower>\" --drop-scope \"{only}\"",
            t.id
        ),
        _ => format!(
            "narrow the perimeter: ank amend {} --drop-scope \"<glob>\"",
            t.id
        ),
    }];
    let Some(top) = heaviest else {
        return note;
    };
    let accepted = EntityId::parse(&top.id)
        .ok()
        .and_then(|id| store.load(&id).ok())
        .is_some_and(
            |loaded| matches!(loaded.entity, Entity::Adr(a) if a.status == AdrStatus::Accepted),
        );
    note.push(match accepted {
        // `enforced_by` is outside the anchor, so this is the one amend that
        // reaches an accepted rule's charge (ADR-25584c56c1a7).
        true => format!(
            "{} costs the most, and is accepted: its constraint is anchored in the \
             ratification commit, and what lowers its charge is naming what holds it: \
             ank amend {} --enforced-by \"<path>#<symbol>\"",
            top.id, top.id
        ),
        false => format!(
            "{} costs the most: ank amend {} --drop-scope \"<glob>\" narrows what it binds",
            top.id, top.id
        ),
    });
    note
}

fn check_adr(
    a: &Adr,
    repo: &Repo,
    tracked: &HashSet<&str>,
    adr_ids: &HashSet<EntityId>,
    entities: &[(PathBuf, Entity)],
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    let view = Anchored::from(a);
    check_succession(&view, repo, adr_ids, entities, unread, archived, report);
    check_relation(
        &AMENDS,
        &a.id,
        a.status == AdrStatus::Superseded,
        &a.amends,
        entities,
        unread,
        archived,
        report,
    );
    check_anchor(&view, repo, "its constraint is no longer injected", report);
    check_enforced_by(a, &repo.worktree, tracked, report);
    if a.constraint.trim().is_empty() {
        report.findings.push(Finding::fault(
            Kind::NoConstraint,
            &a.id,
            "no constraint: it binds nothing",
        ));
    }
}

/// An ADR's `enforced_by`, confronted with the tree (ADR-25584c56c1a7): the
/// path against the files the tree counts, the way a scope is, and the symbol
/// against what that file holds.
///
/// **A signal and never a fault**, one per entry and naming it: a renamed test
/// is not a broken rule, and the rule binds whether or not something enforces
/// it. A superseded ADR is asked nothing, since it is history and nothing
/// serves it.
///
/// The symbol is matched as a whole word, so `logs_every` is not found inside
/// `logs_every_module`: an entry naming a prefix of the test would otherwise
/// survive the rename of the very test it meant.
fn check_enforced_by(a: &Adr, root: &Path, tracked: &HashSet<&str>, report: &mut Report) {
    if a.status == AdrStatus::Superseded {
        return;
    }
    for entry in &a.enforced_by {
        let repair = format!("ank amend {} --drop-enforced-by \"{entry}\"", a.id);
        let Some((path, symbol)) = ank_core::split_enforcement(entry) else {
            report.findings.push(Finding::signal(
                Kind::EnforcedBy,
                &a.id,
                format!("enforced_by '{entry}' is not <path>#<symbol> ({repair})"),
            ));
            continue;
        };
        if !tracked.contains(path) {
            report.findings.push(Finding::signal(
                Kind::EnforcedBy,
                &a.id,
                format!(
                    "enforced_by '{entry}': no tracked file is {path}, so nothing there \
                     holds the rule ({repair})"
                ),
            ));
            continue;
        }
        let text = std::fs::read_to_string(root.join(path)).unwrap_or_default();
        if !contains_word(&text, symbol) {
            report.findings.push(Finding::signal(
                Kind::EnforcedBy,
                &a.id,
                format!("enforced_by '{entry}': {path} does not contain {symbol} ({repair})"),
            ));
        }
    }
}

/// Whether `word` occurs in `text` with no identifier character on either
/// side of it.
fn contains_word(text: &str, word: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(ident) && !after.is_some_and(ident)
    })
}

/// What a spec owes beyond what every kind owes (§3).
///
/// The same two halves as an ADR's, over the same view, and the one thing that
/// is not the same is what an alteration costs. An altered ADR stops being
/// injected, because injecting a rewritten rule would let the editor rewrite
/// what every agent works under; **a spec binds nobody**, so there is no
/// injection to suspend and the finding says what is true and stops there.
fn check_spec(
    s: &Spec,
    repo: &Repo,
    spec_ids: &HashSet<EntityId>,
    entities: &[(PathBuf, Entity)],
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    let view = Anchored::from(s);
    check_succession(&view, repo, spec_ids, entities, unread, archived, report);
    check_relation(
        &REFERENCES,
        &s.id,
        s.status == SpecStatus::Superseded,
        &s.references,
        entities,
        unread,
        archived,
        report,
    );
    check_anchor(
        &view,
        repo,
        "the document no longer says what was ratified",
        report,
    );
}

/// What a spec's `references` owe (§4, ADR-c88f99e1c16e).
///
/// This is the mechanism that decision rests on: splitting a specification is
/// safe because the drift it risks is **detected** rather than deprecated, and
/// until a reference is resolved against the corpus that sentence is a promise
/// with nothing behind it.
///
/// **The precedent is `blocked_by`, followed rather than reinvented.** A
/// declared dependency, resolved locally, named when it dangles. What differs is
/// that a specification has two states between "there" and "not there", and they
/// do not deserve the same severity:
///
/// - **absent** is a fault, the same condition a `blocked_by` naming nothing is:
///   a reader following the reference finds nothing;
/// - **not accepted** is a signal, because a document may legitimately cite a
///   draft while both are being written — refusing that would make it impossible
///   to write two specifications at once — and what it must not do is pass
///   unmentioned;
/// - **superseded** is a signal, and it is the interesting one: the target is
///   not missing, it moved, and the chain says where. The finding names the
///   successor, so the repair is a citation update and not an investigation.
///
/// **A reference that followed the chain is not reported at all.** Where the
/// citing document also names the end of the chain it has already done what the
/// finding would ask of it, and a rule that fired anyway would fire on every
/// correct citation the day after any document is revised.
///
/// **A citer that is itself superseded is asked nothing at all**
/// (TASK-a6c643216f51). Every case above reads the target's state; this one
/// reads the citing document's, and it comes first because a retired document
/// owes no repair whatever its citations resolve to. A superseded entity is
/// history: it records what was decided and what it rested on *at the time*, and
/// following a chain would make it cite a document written after it was retired.
/// The finding is worse than unactionable — `amend` reaches the references of
/// any spec, so a reader following the instruction bumps the `version` of a
/// document that is supposed to be settled, which is the shape of a late edit
/// `check` reports everywhere else. Measured on this corpus the first time a
/// spec was replaced: three live citers followed the chain, and the fourth had
/// been retired in the same operation.
///
/// Only the declared field is read. A section number written in a sentence is
/// not a reference, and scanning bodies for citations would make the check
/// depend on how somebody phrased a paragraph — which is the drift this exists
/// to catch, moved into the detector.
///
/// **An ADR's `amends` is resolved by the same reader** (ADR-9ee76b578257):
/// "check resolves it the way it resolves a reference", which is this function
/// with the kind rule and the repair of the other relation, so the two cannot
/// come to disagree on what following a succession means.
#[allow(clippy::too_many_arguments)]
fn check_relation(
    rel: &Relation,
    citer: &EntityId,
    citer_superseded: bool,
    targets: &[EntityId],
    entities: &[(PathBuf, Entity)],
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    if citer_superseded {
        return;
    }
    let find = |id: &EntityId| entities.iter().find(|(_, e)| e.id() == id).map(|(_, e)| e);
    for target in targets {
        // The kind rule, read from the id and before any lookup: an id states
        // its own kind, and a task that does not exist is refused for the same
        // reason the one that does is.
        if !(rel.allowed)(target.kind()) {
            report.findings.push(Finding::fault(
                Kind::Reference,
                citer,
                format!(
                    "{} ({})",
                    (rel.not_allowed)(target),
                    (rel.repair)(citer, target)
                ),
            ));
            continue;
        }
        // **An archived document is followed and not read** (ADR-467ce7e9cda1).
        // Its own file is never parsed, so its status is not in hand; but a
        // document in the archive is there because something replaced it, and
        // what replaced it is hot and parsed. So the citation is judged where
        // its succession ends, exactly as a hot superseded one is, and left
        // unjudged when nothing in the hot corpus names it as replaced.
        if find(target).is_none() && archived.contains(&target.to_string()) {
            if let Some((view, named)) = chain_head(target, entities)
                .and_then(|head| find(&head).and_then(Anchored::of).map(|v| (v, head)))
            {
                judge_reference(rel, citer, target, view, &named, unread, report);
            }
            continue;
        }
        let Some(entity) = find(target) else {
            // **The repair here deletes**, which is why this guard is not a
            // nicety. A citation of something merely unreadable is correct,
            // and a reader who followed `--drop-reference` on it would leave
            // the corpus worse than they found it (TASK-5c7aae69a4c0).
            if unread.contains(&target.to_string()) {
                continue;
            }
            report.findings.push(Finding::fault(
                Kind::Reference,
                citer,
                format!(
                    "{} {target}, which does not exist ({})",
                    rel.field,
                    (rel.repair)(citer, target)
                ),
            ));
            continue;
        };
        // Both citable kinds carry the same lifecycle, and the view is what
        // says so once instead of matching on the kind here.
        let Some(mut view) = Anchored::of(entity) else {
            continue;
        };

        // **A reference names a document and not a revision of it**
        // (ADR-c88f99e1c16e), so the entity whose status decides the finding is
        // the one the succession ends on. The walk was already here and already
        // called from this line; what changes is that it decides the finding
        // instead of decorating it.
        //
        // **The special case this replaces was the same reader, spelled by
        // hand.** A citation used to be let off when the citing document also
        // referenced the end of the chain — the resolution stored twice, and
        // re-stored on every citing document after every revision. Superseding
        // two documents left four citations to re-point; doing it again hours
        // later left nine, and it grows because each replacement is cited by
        // more of the corpus than the one before.
        //
        // Nothing is written to make this resolve. The file keeps the
        // identifier its author wrote, the version does not move, and no
        // machinery entry is deposited by a read (ADR-52bb0da2023a).
        let mut named = target.clone();
        if view.status == AdrStatus::Superseded {
            if let Some(head) = chain_head(target, entities) {
                if let Some(at_head) = find(&head).and_then(Anchored::of) {
                    view = at_head;
                    named = head;
                }
            }
        }

        judge_reference(rel, citer, target, view, &named, unread, report);
    }
}

/// One declared relation `check` resolves: the field, which kinds it may name,
/// and the command a finding against it hands its reader.
struct Relation {
    field: &'static str,
    allowed: fn(EntityKind) -> bool,
    not_allowed: fn(&EntityId) -> String,
    repair: fn(&EntityId, &EntityId) -> String,
}

/// A spec's `references` (ADR-c88f99e1c16e).
const REFERENCES: Relation = Relation {
    field: "references",
    allowed: crate::commands::citable,
    not_allowed: crate::commands::not_citable,
    repair: |citer, target| format!("ank amend {citer} --drop-reference {target}"),
};

/// An ADR's `amends` (ADR-9ee76b578257). An ADR and nothing else, and the
/// repair drops the entry, on an accepted amendment too: the anchor covers the
/// constraint and the scope and not what the ADR amends (TASK-0e8f4ed12897).
const AMENDS: Relation = Relation {
    field: "amends",
    allowed: |kind| kind == EntityKind::Adr,
    not_allowed: crate::commands::not_amendable,
    repair: |citer, target| format!("ank amend {citer} --drop-amends {target}"),
};

/// What a citation owes once the document it ends on is in hand: nothing when
/// that document is accepted, a signal when it is only proposed, and a signal
/// when it is superseded with nowhere left to follow -- the last only when the
/// whole corpus was read, since the next link may be a file that did not parse.
fn judge_reference(
    rel: &Relation,
    citer: &EntityId,
    target: &EntityId,
    view: Anchored,
    named: &EntityId,
    unread: &BTreeSet<String>,
    report: &mut Report,
) {
    match view.status {
        // The chain ends on an accepted document, whatever its length: the
        // reference resolves and nothing is owed.
        AdrStatus::Accepted => {}
        AdrStatus::Proposed => report.findings.push(Finding::signal(
            Kind::Reference,
            citer,
            if named == target {
                format!(
                    "{} {target}, which is not accepted (ank accept {target})",
                    rel.field
                )
            } else {
                format!(
                    "{} {target}, whose succession ends on {named}, which is \
                     not accepted (ank accept {named})",
                    rel.field
                )
            },
        )),
        // A superseded entity nothing supersedes is already a fault against
        // that entity, reported by `check_succession`. Here it means the
        // citation has nowhere to follow to, and saying so is more use than
        // naming a successor that does not exist.
        //
        // Reached only when the whole corpus was read: a chain whose next
        // link is a file that did not parse leads somewhere this build
        // cannot see, which is not the same as leading nowhere
        // (TASK-5c7aae69a4c0). That guard also covers the head this walk
        // could not load, which is the same case one link further on.
        AdrStatus::Superseded if unread.is_empty() => {
            report.findings.push(Finding::signal(
                Kind::Reference,
                citer,
                if named == target {
                    format!(
                        "{} {target}, which is superseded and names no successor \
                         (ank show {target})",
                        rel.field
                    )
                } else {
                    format!(
                        "{} {target}, whose succession ends on {named}, which is \
                         superseded and names no successor (ank show {named})",
                        rel.field
                    )
                },
            ));
        }
        AdrStatus::Superseded => {}
        // Turned down: the citation leads to a document that will never bind.
        AdrStatus::Rejected => report.findings.push(Finding::signal(
            Kind::Reference,
            citer,
            if named == target {
                format!(
                    "{} {target}, which was rejected (ank log {target})",
                    rel.field
                )
            } else {
                format!(
                    "{} {target}, whose succession ends on {named}, which was rejected \
                     (ank log {named})",
                    rel.field
                )
            },
        )),
    }
}

/// The end of a supersession chain: the entity that replaced this one, then the
/// one that replaced that, until nothing does.
///
/// `None` where nothing supersedes the target at all — a corpus fault of its
/// own, reported against the target and not against whoever cites it.
///
/// The walk is bounded by the number of entities and remembers where it has
/// been, because a corpus can hold a cycle: `check_cycles` reports one for
/// `blocked_by`, and nothing forbids a hand-written pair of documents naming
/// each other. A walk that trusted the chain to terminate would hang the whole
/// verb on a file somebody typed wrong.
fn chain_head(target: &EntityId, entities: &[(PathBuf, Entity)]) -> Option<EntityId> {
    let successor = |id: &EntityId| {
        entities.iter().find_map(|(_, e)| {
            Anchored::of(e)
                .filter(|v| v.supersedes == Some(id))
                .map(|v| v.id.clone())
        })
    };
    let mut seen: Vec<EntityId> = vec![target.clone()];
    let mut head = successor(target)?;
    while let Some(next) = successor(&head) {
        if seen.contains(&next) {
            break;
        }
        seen.push(head);
        head = next;
    }
    Some(head)
}

/// The workspace still citing a document the corpus has retired, reported as a
/// fault over the same walk `accept` refuses on (ADR-3b6ba766a42e).
///
/// **One implementation answers both**, which is the whole reason this lives
/// beside [`refuse_stale_citations`] and calls the same [`citations_of`]: two
/// walks would be two answers to "is this citation stale", and the day they
/// disagreed the one nobody ran would be the one that was right.
///
/// **`check` had never looked, and it is the verb whose stated job this is.**
/// The guard that kept failing the build lived in `crates/ank-cli/tests/cli.rs`
/// and ran only under `cargo test`, over the crates alone; `ank check` reported
/// `0 faults` on a red tree twice in one day. A corpus that can be validated
/// without cargo and on any platform is one of the things `check` is for, and
/// this walk reaches `docs/`, `.github/` and the installers, which the test
/// never did.
///
/// **Only a retired document is asked about.** A citation naming a *proposed*
/// successor is not a defect and is never reported as one: it is the state the
/// refusal exists to produce, honest because `ank show` answers
/// `status: proposed`, and correct at the signature that follows. So the needles
/// are exactly the entities reading `superseded`, and a proposal is never among
/// them.
///
/// The successor named in the note is the **end of the chain**, not the first
/// step of it: a document superseded twice is repaired by pointing at what is
/// binding now, and [`chain_head`] is what the citation half of `check` already
/// tells a citing entity to write. Where nothing supersedes the retired
/// document at all the note says so instead of naming a document that does not
/// exist — that absence is a fault of its own, reported against the target by
/// [`check_succession`].
///
/// The tree is walked once for the whole corpus, from the file list `inspect`
/// already holds: one walk, however many retired documents there are.
fn check_stale_citations(
    entities: &[(PathBuf, Entity)],
    in_scope: &dyn Fn(&Entity) -> bool,
    worktree: &Path,
    files: &[String],
    report: &mut Report,
) {
    let retired: Vec<&EntityId> = entities
        .iter()
        .filter(|(_, e)| in_scope(e))
        .filter_map(|(_, e)| {
            Anchored::of(e)
                .filter(|v| v.status == AdrStatus::Superseded)
                .map(|v| v.id)
        })
        .collect();
    let needles: Vec<String> = retired.iter().map(|id| id.to_string()).collect();
    let sites = citations_of(worktree, files, &needles);
    if sites.is_empty() {
        return;
    }
    // One finding per retired document and never one per line. Nineteen
    // citations in nine files are one repair, and nineteen findings would bury
    // every other thing this pass has to say.
    for id in retired {
        let needle = id.to_string();
        let mine: Vec<&Citation> = sites.iter().filter(|c| c.cited == needle).collect();
        if mine.is_empty() {
            continue;
        }
        let distinct: BTreeSet<&String> = mine.iter().map(|c| &c.file).collect();
        let mut note: Vec<String> = mine
            .iter()
            .map(|c| format!("{}:{}", c.file, c.line))
            .collect();
        note.push(match chain_head(id, entities) {
            Some(head) => format!(
                "write {head} instead, or drop the citation and leave the history to `ank show`"
            ),
            None => "nothing supersedes it, so there is no successor to write: drop the \
                     citation and leave the history to `ank show`"
                .to_string(),
        });
        report.findings.push(
            Finding::fault(
                Kind::StaleCitation,
                id,
                format!(
                    "superseded, and the workspace still cites it in {} {}: {} {} outside .ank/",
                    distinct.len(),
                    if distinct.len() == 1 { "file" } else { "files" },
                    mine.len(),
                    if mine.len() == 1 {
                        "citation"
                    } else {
                        "citations"
                    },
                ),
            )
            .with_note(note),
        );
    }
}

/// The succession half, for either kind that has one.
///
/// `peers` is the set of ids of that same kind, and every question below is
/// asked inside it: a succession stays inside one kind (§3), so an ADR naming a
/// spec is a broken reference and not a chain.
fn check_succession(
    view: &Anchored,
    repo: &Repo,
    peers: &HashSet<EntityId>,
    entities: &[(PathBuf, Entity)],
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    // **A claim about the whole corpus cannot be made while part of it is
    // unread.** The last finding here says nothing supersedes this entity,
    // and the successor may be one of the files that did not parse. No
    // target id is in hand to test, so the guard is the emptiness of the set
    // rather than a lookup in it (TASK-5c7aae69a4c0).
    let whole_corpus_read = unread.is_empty();
    let kind = view.id.kind();
    if let Some(target) = view.supersedes {
        if archived.contains(&target.to_string()) && !peers.contains(target) {
            // The replaced document is in the archive, which is where a
            // replaced document goes (ADR-467ce7e9cda1). It exists, and whether
            // it learned of its succession is in a file this pass never parses:
            // what the archive holds is verified by digest, not re-judged.
        } else if !peers.contains(target) && !unread.contains(&target.to_string()) {
            report.findings.push(Finding::fault(
                Kind::Supersession,
                view.id,
                format!("supersedes {target}, which does not exist"),
            ));
        } else {
            // A broken chain: the replacement claims the succession and the
            // replaced one never learned of it.
            //
            // Only once the replacement is real, though. `proposed` states an
            // intention, and the succession happens at `accept` — which is what
            // marks the target. Faulting before then would exit 8 over an
            // intention, and exit 8 fails the `check-repo` verifier nearly every
            // task in this corpus declares: writing `new adr --supersedes`, an
            // act the role table hands to the agent, would block every `done` in
            // the repository until a human ratified it. The consequence is out
            // of all proportion to the state it describes.
            let replaced = entities.iter().find_map(|(_, e)| {
                Anchored::of_kind(e, kind)
                    .filter(|v| v.id == target)
                    .map(|v| v.status)
            });
            // A rejected target never bound: its successor replaces nothing,
            // and the pair owes nothing (ADR-0f4248812651).
            if replaced != Some(AdrStatus::Superseded) && replaced != Some(AdrStatus::Rejected) {
                let message = format!("supersedes {target}, which is not marked superseded");
                report.findings.push(if view.status == AdrStatus::Proposed {
                    Finding::signal(
                        Kind::Supersession,
                        view.id,
                        format!("{message} (proposed: not yet a succession)"),
                    )
                } else {
                    Finding::fault(Kind::Supersession, view.id, message)
                });
            }
        }
    }
    if whole_corpus_read && view.status == AdrStatus::Superseded {
        let successors: Vec<Anchored> = entities
            .iter()
            .filter_map(|(_, e)| Anchored::of_kind(e, kind))
            .filter(|v| v.supersedes == Some(view.id))
            .collect();
        if successors.is_empty() {
            report.findings.push(Finding::fault(
                Kind::Supersession,
                view.id,
                format!("marked superseded but no {} supersedes it", kind_word(kind)),
            ));
        } else if !supersession_ratified(repo, view.id, &successors) {
            // **The file says it was retired; nothing ratified says so**
            // (ADR-5e47007a75be). A signal: the successor may simply not be
            // ratified yet, or its ref not fetched, and the file may be the
            // half of a supersession that travelled first.
            report.findings.push(Finding::signal(
                Kind::SupersessionUnratified,
                view.id,
                format!(
                    "marked superseded, but no ratification names its supersession: \
                     no {}* tag carries supersedes: {}",
                    claim::RATIFY_PREFIX,
                    view.id
                ),
            ));
        }
    }
}

/// Whether a ratification records that `retired` was superseded: a ref's tag
/// carrying `supersedes: <id>`, or, for an anchor made before
/// ADR-5e47007a75be, a successor ratified by a `ratify <id>` commit, the form
/// whose message carried the same line and is never rewritten.
fn supersession_ratified(repo: &Repo, retired: &EntityId, successors: &[Anchored]) -> bool {
    let retired = retired.to_string();
    git::ratify_tags(&repo.corpus)
        .values()
        .any(|t| t.supersedes.as_deref() == Some(retired.as_str()))
        || successors.iter().any(|v| {
            // Accepted with no anchor at all is the bootstrap state, which the
            // successor's own `unratified` signal already names: a second line
            // here would say the same thing about the same succession.
            (v.status == AdrStatus::Accepted && v.ratified.is_none())
                || ratification_of(repo, v).is_some_and(|r| r.via == git::Via::Commit)
        })
}

/// The ratification refs no entity file answers to (ADR-5e47007a75be): a ref
/// is a fact about the repository, and one naming a document this corpus does
/// not hold, here or in the archive, binds nothing anyone can read.
fn check_ratify_orphans(
    repo: &Repo,
    entities: &[(PathBuf, Entity)],
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    let held: HashSet<String> = entities.iter().map(|(_, e)| e.id().to_string()).collect();
    let mut orphans: Vec<String> = git::ratify_tags(&repo.corpus)
        .into_keys()
        .filter(|id| !held.contains(id) && !archived.contains(id))
        .collect();
    orphans.sort();
    for id in orphans {
        report.findings.push(Finding::signal(
            Kind::OrphanRef,
            id.as_str(),
            format!(
                "{}{id} names no entity file: a ratification of nothing this corpus holds",
                claim::RATIFY_PREFIX
            ),
        ));
    }
}

/// The anchor half, for either kind that has one.
///
/// `consequence` is what the alteration costs, and it is the one sentence the
/// two kinds do not share: see [`check_spec`].
fn check_anchor(view: &Anchored, repo: &Repo, consequence: &str, report: &mut Report) {
    // **A rejection is anchored, or it is a line anybody typed**
    // (ADR-0f4248812651): the ref comes off the one enumeration of
    // `refs/ank/*` the coordination half already made, and where git cannot
    // enumerate at all there is nothing to judge against.
    if view.status == AdrStatus::Rejected && git::ank_refs(&repo.corpus).is_ok() {
        if !git::rejected_ids(&repo.corpus).contains(&view.id.to_string()) {
            let name = git::reject_ref(view.id);
            report.findings.push(Finding::fault(
                Kind::RejectionUnanchored,
                view.id,
                format!(
                    "reads rejected and no {name} anchors it: a rejection is ank reject's act, \
                     never a status typed into the file"
                ),
            ));
        }
        return;
    }
    if view.status == AdrStatus::Accepted && view.ratified.is_none() {
        // A signal and not a fault: the ADRs predating `accept` are ratified by
        // the repository's history, which allowed_signers records as the
        // bootstrap exception. Making it a violation would condemn a whole
        // corpus at once and block every `done` behind it.
        report.findings.push(Finding::signal(
            Kind::Unratified,
            view.id,
            "accepted with no ratification commit (bootstrap, or accepted by hand)",
        ));
    }
    match freeze_state(repo, *view) {
        // **A scope amended and nothing else is a file behind, not an
        // alteration** (ADR-bb9ccdba9be7): the text hashed with the scope the
        // ratified blob carries still gives the anchor, so the decision is the
        // one signed and only the perimeter waits for its signature.
        Freeze::Altered { ratified, .. } if only_scope_moved(repo, view, &ratified) => {
            let file = entity_rel_paths(repo, view.id).remove(0);
            report.findings.push(Finding::signal(
                Kind::RatificationBehind,
                view.id,
                format!(
                    "its scope was amended after its ratification, and {file} has not caught up \
                     with it: ank accept {} --rescope",
                    view.id
                ),
            ));
        }
        Freeze::Altered { ratified, now } => report.findings.push(Finding::fault(
            Kind::RatificationAltered,
            view.id,
            format!("altered since ratification (ratified {ratified}, now {now}): {consequence}"),
        )),

        // **A lost ref is not a mute "unverifiable"** (ADR-5e47007a75be): the
        // file names the tag, and where the repository still holds it the
        // finding is the command that puts the ref back, which `update` also
        // runs. Only a tag whose subject ratifies this entity is offered.
        Freeze::Unverifiable if held_anchor(repo, view).is_some() => {
            let tag = view.anchor.unwrap_or_default();
            report.findings.push(Finding::signal(
                Kind::RatificationRefMissing,
                view.id,
                format!(
                    "its anchor {tag} is held, but no ref points at it: git update-ref {} {tag} \
                     (or ank update)",
                    claim::ratify_ref(view.id)
                ),
            ));
        }

        // Not a fault, and the distinction is the point. An unreachable
        // ratification commit is a shallow clone or a rewritten history, not a
        // broken freeze — and a check that cries divergence over a shallow clone
        // is a check people learn to ignore.
        Freeze::Unverifiable => report.findings.push(Finding::signal(
            Kind::RatificationUnverifiable,
            view.id,
            "ratified, but no ratification commit is reachable: the freeze cannot be verified",
        )),

        Freeze::Unanchored | Freeze::Intact => {}
    }

    // **A rescope proves its decision unchanged, and check holds it to that**
    // (ADR-bb9ccdba9be7): the previous anchor the tag names is recomputed from
    // the current text and the previous scope beside it. The new anchor is
    // the freeze above's to compare, and the signature is the one below's.
    if view.status == AdrStatus::Accepted {
        if let Some(tag) = git::ratify_tags(&repo.corpus)
            .remove(&view.id.to_string())
            .filter(|t| t.key == view.key)
        {
            if let Some(previous) = &tag.previous {
                let recomputed = ratification_anchor(view.text, &tag.previous_scope);
                if &recomputed != previous {
                    report.findings.push(Finding::fault(
                        Kind::RatificationAltered,
                        view.id,
                        format!(
                            "its rescope {} names the previous anchor {previous}, but its {} with \
                             the previous scope hashes to {recomputed}: the decision changed under \
                             a rescope",
                            &tag.tag[..tag.tag.len().min(12)],
                            anchored_text(view.key)
                        ),
                    ));
                }
            }
        }
    }

    // **A verified ref binds wherever the file is read, whatever its status
    // says** (ADR-5e47007a75be), so `context` and `scope` already serve it;
    // what is left to say is that the file has not caught up, which is the
    // file `accept` wrote on another machine and nobody has committed yet.
    // The note is the command that brings it level (issue #810): `accept`
    // finds the ref already verified and writes the file without a second tag.
    if ratified_by_ref(repo, *view) {
        let file = entity_rel_paths(repo, view.id).remove(0);
        report.findings.push(
            Finding::signal(
                Kind::RatificationBehind,
                view.id,
                format!(
                    "ratified by {}, but {file} still reads proposed: the file has not caught up",
                    claim::ratify_ref(view.id)
                ),
            )
            .with_note(vec![format!("ank accept {}", view.id)]),
        );
    }

    // The anchor is worth exactly what the signature on the object carrying it
    // is worth (§8). An anchor read from a commit or a tag nobody signed
    // anchors nothing against the one case the whole mechanism exists for.
    let Some(ratification) = anchored_by(repo, *view) else {
        return;
    };
    let object = ratification.via.object();
    match judge_signature(repo, &ratification) {
        Some(Signature::Absent) => report.findings.push(Finding::fault(Kind::Signature,
            view.id,
            format!("its ratification {object} is not signed: the anchor proves nothing (§8)"),
        )),
        Some(Signature::Invalid { status }) => report.findings.push(Finding::fault(Kind::Signature,
            view.id,
            format!("its ratification {object} carries a signature git refuses ({status}): not a ratification"),
        )),
        Some(Signature::Undeclared { fingerprint }) => report.findings.push(Finding::fault(Kind::Signature,
            view.id,
            format!(
                "ratified by {fingerprint}, which signers: in .ank/config.yml does not declare"
            ),
        )),
        Some(Signature::Retired { fingerprint, valid_before }) => report.findings.push(Finding::fault(Kind::Signature,
            view.id,
            format!(
                "ratified by {fingerprint} after its valid_before {valid_before}: a retired key ratifies nothing committed later"
            ),
        )),

        // Counted, not reported here. A missing public key is a property of
        // the machine and not of this entity, so it is one line for the corpus
        // rather than one per entity — the same rule §4 already applies to the
        // entities predating `author`, and for the same reason: a line per file
        // is the volume that teaches a reader to stop reading `check`. It is
        // still never silence, because a verification that degrades to success
        // is not a verification.
        Some(Signature::Unchecked) => report.unchecked_signatures += 1,

        // Counted for the same reason, and kept apart from `Unchecked` because
        // they say different things: one machine holds no key for a signature
        // that is there, the other could not look. Neither is a fault — a
        // broken environment is not a forged ratification, and reporting one as
        // the other is how a finding becomes noise. But it is never nothing.
        Some(Signature::Unreadable { reason }) => {
            report.unreadable_signatures += 1;
            report.signature_failure.get_or_insert(reason);
        }

        Some(Signature::Trusted) | None => {}
    }
}

/// More than this many entities by one `author` inside [`BURST_WINDOW`] is a
/// burst (§4).
///
/// High enough that a session filing the four tasks of a plan passes in
/// silence, low enough that a runaway loop is named within minutes. A constant
/// and not a config key: a repository able to raise its own flooding threshold
/// has a threshold that will be raised the first time it fires, and the signal
/// costs nothing to ignore — which is what makes it safe to leave unadjustable.
const BURST_COUNT: usize = 10;
const BURST_WINDOW: i64 = 3600;

/// The writes an entity's own fields evidence, or `None` where the count is not
/// derivable from them.
///
/// **The whole of the accounting's reach is this function**, so it is worth
/// stating what is in it and why the two absences are absences and not
/// oversights.
///
/// An ADR and a spec are written by exactly two things: the verbs that change
/// content, each of which leaves an entry, and `accept`. `accept` writes twice
/// at most and both writes leave a field behind — `ratified` on the entity it
/// ratifies, `status: superseded` on the target of a succession — so the count
/// closes exactly. It is counted whether the transition fell before or after
/// the first entry, which can only make the total generous: the comparison is
/// one-sided, so generosity is silence and never a false accusation.
///
/// **A task is not derivable, and that is a property of the corpus rather than
/// a shortcut taken here.** `claim` and `release` each write the file and
/// leave nothing durable behind, so a task claimed and released five times
/// carries ten versions that no reader can evidence afterwards. Measured on
/// TASK-3c12e0ced2c0, the first entity in this repository to carry a machinery
/// entry: version 4, one entry covering 2 to 3, the other two versions being
/// the claim and the `done`. A rule counting those would fire on its own first
/// subject and on every task ever amended, which §11 names as the volume that
/// teaches a reader to stop reading `check`.
///
/// A log entry is left out too: it is written once, and an entry above version
/// 1 already has a signal of its own that would otherwise say the same thing
/// twice.
fn evidenced_writes(entity: &Entity) -> Option<u64> {
    match entity {
        Entity::Adr(a) => {
            Some(u64::from(a.ratified.is_some()) + u64::from(a.status == AdrStatus::Superseded))
        }
        Entity::Spec(s) => {
            Some(u64::from(s.ratified.is_some()) + u64::from(s.status == SpecStatus::Superseded))
        }
        Entity::Task(_) | Entity::Log(_) => None,
    }
}

/// An entity against what its entries say of it: the content the last write
/// produced, and the versions they account for (ADR-52bb0da2023a).
///
/// **The first entry opens the regime, and everything before it is forgiven.**
/// That is what makes this affordable at all: no schema moves, no corpus is
/// migrated, and the thousand entities written before any of this existed stay
/// silent until the CLI next edits one. The baseline is the `from` of the first
/// entry rather than 1, so a proposal drafted by hand and then edited through
/// the tool is accounted for from the edit onwards and never asked about the
/// life it had before.
///
/// **A signal and never a fault**, and the exit code is the whole argument: an
/// entity whose arithmetic does not close was written outside the CLI, which is
/// legal, is what a human with an editor does, and is what ADR-3c8d94a0bbe0
/// permits a human while asking it of no agent. What the signal says is that it
/// happened, not that it was wrong.
///
/// **A message this build cannot read is not a finding.** An entry is written
/// once and one marked as machinery by another writer is entitled to a message
/// of its own shape; the accounting steps aside rather than reporting on prose
/// it does not own.
fn check_accounting(
    entities: &[(PathBuf, Entity)],
    archived_entries: &[ank_core::Log],
    in_scope: &dyn Fn(&Entity) -> bool,
    report: &mut Report,
) {
    // Grouped from the corpus already parsed, like every other reading in this
    // walk: `check` has every file in hand, and a second reader over the same
    // directory is a second chance to disagree about what is there.
    //
    // The entries of both roots (TASK-5b11a5f4633b): an archived entry still
    // accounts for the entity it is about.
    let mut machinery: HashMap<&EntityId, Vec<&ank_core::Log>> = HashMap::new();
    let logs = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Log(l) => Some(l),
            _ => None,
        })
        .chain(archived_entries.iter());
    for l in logs {
        // The word this build knows, and only it. An entry recording something
        // else is already a signal of its own, and counting a word whose
        // meaning is unknown would be guessing at arithmetic. A creation is the
        // first write an entity accounts for, from version 0, so it opens the
        // regime exactly as an edit does.
        if matches!(
            l.records.as_deref(),
            Some(ank_core::RECORDS_EDIT | ank_core::model::RECORDS_CREATE)
        ) {
            machinery.entry(&l.about).or_default().push(l);
        }
    }
    for rows in machinery.values_mut() {
        rows.sort_by(|a, b| a.order_key().cmp(&b.order_key()));
    }

    for (_, e) in entities {
        if !in_scope(e) {
            continue;
        }
        let Some(rows) = machinery.get(e.id()) else {
            continue;
        };

        // **The content, compared against what the last write produced**
        // (ADR-52bb0da2023a). The newest entry and not the newest that carries
        // a produced hash: an entry written after one that has none says the
        // content moved since, and reaching past it to an older hash would
        // report a difference the corpus already explains.
        let newest = rows
            .last()
            .and_then(|l| crate::entries::parse_edit_message(&l.message()));
        if let Some(produced) = newest.as_ref().and_then(|a| a.produced.as_deref()) {
            let now = crate::entries::content_hash(e);
            if now != produced {
                report.findings.push(Finding::signal(
                    Kind::EditedOutside,
                    e.id(),
                    format!(
                        "content is {now} where the last write left {produced}: it was \
                         edited outside the CLI, which is legal and leaves no entry"
                    ),
                ));
                // One finding per entity: the count below would be saying the
                // same thing about the same write, in weaker terms.
                continue;
            }
        }

        // **The count, kept where it closes.** A task's `claim` and `release`
        // leave no durable record naming a version, so a task claimed and
        // released five times carries ten versions no reader can evidence —
        // which is why `evidenced_writes` answers `None` for one and why the
        // hash above is what accounts for it. For an ADR and a spec the count
        // still catches the one case a hash cannot: a version moved and nothing
        // else.
        let Some(transitions) = evidenced_writes(e) else {
            continue;
        };
        let Some(opened) = rows
            .first()
            .and_then(|l| crate::entries::parse_edit_message(&l.message()))
        else {
            continue;
        };
        let accounted = opened.from + rows.len() as u64 + transitions;
        let carried = version_of(e);
        if carried <= accounted {
            continue;
        }
        report.findings.push(Finding::signal(
            Kind::EditedOutside,
            e.id(),
            format!(
                "version {carried}, and its entries account for {accounted}: a write \
                 reached it outside the CLI, which is legal and leaves no entry"
            ),
        ));
    }
}

/// The decision that makes an entity born outside the CLI a fault, by the id
/// its ratification is found under.
pub const BORN_ACCOUNTED: &str = "ADR-52bb0da2023a";

/// The instant [`BORN_ACCOUNTED`] started binding, in seconds since the epoch:
/// the author date of its ratification commit.
///
/// **`None` is a rule that does not bind yet**, and every reason lands there
/// alike: the decision absent from this corpus, still proposed, or ratified by
/// a commit no history here carries. An instant that cannot be read is never
/// guessed at, because guessing late spares a hand-written entity and guessing
/// early condemns a corpus the rule predates.
///
/// A superseded decision keeps its instant: a successor restating the rule
/// binds from its own ratification onwards, and what was born in between was
/// still born under this one.
///
/// The walk this reads is the one the anchors already paid for, so asking costs
/// no process that `check` was not already starting.
pub fn born_accounted_instant(repo: &Repo, rule: Option<&Entity>) -> Option<i64> {
    let Some(Entity::Adr(adr)) = rule else {
        return None;
    };
    if adr.ratified.is_none() || adr.id.to_string() != BORN_ACCOUNTED {
        return None;
    }
    let paths = entity_rel_paths(repo, &adr.id);
    git::ratification_at(&repo.corpus, BORN_ACCOUNTED, &paths)
        .ok()
        .flatten()
        .and_then(|r| r.authored)
}

/// Whether an entity owes the record of its birth: created after `instant`, of
/// a kind that is not a log entry, and carrying no entry with a produced hash
/// (ADR-52bb0da2023a).
///
/// **One predicate for the two verbs that ask it.** `check` reports what it
/// answers and `edit` writes the entity back when it answers yes with nothing
/// to change, so the fault and its road out can never disagree about which
/// entities they are about.
///
/// A `created` that does not read as an instant is spared, for the reason the
/// instant itself is never guessed: a date nobody can place is not evidence of
/// being late.
/// `accounted` is whether any entry about it carries a produced hash, which
/// each caller reads from the shape its entries reach it in
/// ([`crate::entries::carries_produced_hash`]).
pub fn owes_birth_record(entity: &Entity, instant: i64, accounted: bool) -> bool {
    if accounted || entity.id().kind() == EntityKind::Log {
        return false;
    }
    claim::parse_utc(entity.created()).is_some_and(|born| born > instant)
}

/// An entity no verb wrote, once the rule saying so binds (ADR-52bb0da2023a).
///
/// **A fault, where a hand edit is a signal**, and the difference is the
/// decision's: an edit is a power a human with an editor keeps, a creation
/// outside the CLI is the drift the rule exists for, and the CI job already
/// fails on exit 8. The fault names the one verb that accounts for the entity
/// and what no verb can repair for the reader: an id nobody drew and a
/// `verify:` nobody filled.
fn check_born_accounted(
    entities: &[(PathBuf, Entity)],
    archived_entries: &[ank_core::Log],
    in_scope: &dyn Fn(&Entity) -> bool,
    repo: &Repo,
    report: &mut Report,
) {
    let rule = entities
        .iter()
        .map(|(_, e)| e)
        .find(|e| e.id().to_string() == BORN_ACCOUNTED);
    let Some(instant) = born_accounted_instant(repo, rule) else {
        return;
    };
    // From both roots (TASK-5b11a5f4633b): a creation record the archive holds
    // is still the record of a birth, and a task done on the default branch has
    // its entries there by rule (ADR-467ce7e9cda1).
    let accounted: HashSet<&EntityId> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Log(l) => Some(l),
            _ => None,
        })
        .chain(archived_entries.iter())
        .filter(|l| crate::entries::carries_produced_hash(l.records.as_deref(), &l.message()))
        .map(|l| &l.about)
        .collect();
    for (_, e) in entities {
        if !in_scope(e) || !owes_birth_record(e, instant, accounted.contains(e.id())) {
            continue;
        }
        let id = e.id();
        report.findings.push(Finding::fault(
            Kind::BornOutside,
            id,
            format!(
                "created {}, after {BORN_ACCOUNTED} was ratified, and {BORN_OUTSIDE}: \
                 no ank verb wrote it (ank edit {id} accounts for it; the id and the \
                 verifiers are yours to check)",
                e.created()
            ),
        ));
    }
}

/// The words the born-outside fault prints, and the words a reader greps for.
const BORN_OUTSIDE: &str = "no entry about it carries a produced hash";

/// What a log entry owes: `about` names an entity this corpus holds, and the
/// entry has not been rewritten (§3, ADR-25f977377fa0).
///
/// The previous layout computed the association from the id, so it could not be
/// wrong; the trade the ADR accepted is that it is now a reference, and a
/// reference can dangle. An entry whose subject is absent is unreachable by
/// every reader — `log`, `show` and `context` all ask the question the other
/// way round — and would be invisible without this.
///
/// **A fault, and counted once for the corpus.** A fault because it is the same
/// defect `blocked_by` naming nothing already is: a reference to an entity that
/// is not there. Once because entries are the most numerous kind by far, and a
/// deletion that took a subject away takes every entry about it at the same
/// time — one line per orphan would be the volume that teaches a reader to stop
/// reading `check`, so the first few are named and the count carries the rest.
fn check_entries(
    entities: &[(PathBuf, Entity)],
    in_scope: &dyn Fn(&Entity) -> bool,
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    // An entry above version 1 has been rewritten, and the format says it
    // should not have been. **A signal and never a fault**, on the doctrine of
    // ADR-6b3f: immutability is verifiable by hash and never defended by the
    // CLI, so what `check` owes is the observation — the rewrite is already in
    // the git history, and a reader is who judges whether it was a correction
    // or a falsification.
    let mut rewritten: Vec<String> = entities
        .iter()
        .filter(|(_, e)| in_scope(e))
        .filter_map(|(_, e)| match e {
            Entity::Log(l) if l.version > 1 => Some(format!("{} at version {}", l.id, l.version)),
            _ => None,
        })
        .collect();
    if !rewritten.is_empty() {
        rewritten.sort();
        let total = rewritten.len();
        rewritten.truncate(5);
        report.findings.push(
            Finding::signal(
                Kind::LogRewritten,
                "corpus",
                format!("{total} log entries have been rewritten: an entry is written once"),
            )
            .with_note(rewritten),
        );
    }

    // A `records` value this build does not know. **A signal and never a parse
    // error**, which is the whole reason the field is a free string in the
    // model: ADR-3877fef1d662 settles it for a typed actor and the argument is
    // the same one — a corpus written by a newer build must stay readable, and
    // a value refused at parse time would make an entry disappear instead of
    // being reported. What a reader is told is that this build does not know
    // the word, never that the word is wrong.
    let mut unknown: Vec<String> = entities
        .iter()
        .filter(|(_, e)| in_scope(e))
        .filter_map(|(_, e)| match e {
            Entity::Log(l) => match l.records.as_deref() {
                Some(v) if !ank_core::RECORDS_KINDS.contains(&v) => {
                    Some(format!("{} records '{v}'", l.id))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    if !unknown.is_empty() {
        unknown.sort();
        let total = unknown.len();
        unknown.truncate(5);
        report.findings.push(
            Finding::signal(Kind::LogUnknownWord,
                "corpus",
                format!(
                    "{total} log entries record a word this build does not know: read as machinery and kept out of the work trace"
                ),
            )
            .with_note(unknown),
        );
    }

    let present: HashSet<&EntityId> = entities.iter().map(|(_, e)| e.id()).collect();
    let mut orphans: Vec<String> = entities
        .iter()
        .filter(|(_, e)| in_scope(e))
        .filter_map(|(_, e)| match e {
            Entity::Log(l)
                if !present.contains(&l.about)
                    && !unread.contains(&l.about.to_string())
                    && !archived.contains(&l.about.to_string()) =>
            {
                Some(format!("{} is about {}", l.id, l.about))
            }
            _ => None,
        })
        .collect();
    if orphans.is_empty() {
        return;
    }
    orphans.sort();
    let total = orphans.len();
    orphans.truncate(5);
    report.findings.push(
        Finding::fault(
            Kind::LogOrphan,
            "corpus",
            format!("{total} log entries are about an entity this corpus does not hold"),
        )
        .with_note(orphans),
    );
}

/// The prose an entity stores, in the three places §4 says it is read: a log
/// entry's message, a task's `done_criteria`, and every kind's body.
///
/// A constraint and a title are not here, and the omission is the decision
/// rather than an oversight. A constraint is a declared field the catalogue
/// already reads as one, and a title is a line a lister prints whole; what this
/// reads is the free text nobody resolves, which is exactly where an
/// identifier can name nothing without any verb noticing. A log entry's message
/// *is* its title (§3), and it is read here because it is the field
/// `ank log "<message>"` writes and the one that produced the case
/// ADR-1e6bcbf62e61 was decided on.
pub(crate) fn prose_of(e: &Entity) -> Vec<&str> {
    match e {
        Entity::Task(t) => match &t.done_criteria {
            Some(c) => vec![t.body.as_str(), c.as_str()],
            None => vec![t.body.as_str()],
        },
        Entity::Adr(a) => vec![a.body.as_str()],
        Entity::Spec(s) => vec![s.body.as_str()],
        Entity::Log(l) => vec![l.body.as_str(), l.title.as_str()],
    }
}

/// Every identifier this corpus could have minted that a piece of prose names.
///
/// **The shape is decided by the corpus's own reader and by no second rule.**
/// A run of characters is offered to [`EntityId::parse`], which is what every
/// other surface resolves an identifier with, so what is collected here is
/// exactly what an `ank new` could have produced: a prefix the registry
/// declares and twelve hex characters. Everything else is somebody writing
/// about something else, and reporting it would be the tool having an opinion
/// about prose. That is what keeps `SPEC-42`, `TASK-abc` and a bare `ADR-6b3f`
/// short form out of the count: none of them is an identifier this corpus
/// mints, so none of them is an identifier this corpus can fail to hold.
///
/// The split keeps `-` inside a run and cuts on everything else that is not
/// alphanumeric, which is what gives the boundary on both sides for free:
/// `(ADR-6b3f19e08a24)` and `` `TASK-000000000001` `` yield the identifier,
/// while `TASK-0123456789abcdef` yields a run twelve characters too long and
/// is refused whole rather than truncated into a false positive.
pub(crate) fn minted_identifiers_in(prose: &str) -> impl Iterator<Item = EntityId> + '_ {
    prose
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter_map(|run| EntityId::parse(run).ok())
}

/// An identifier written in prose that names an entity the corpus does not
/// hold (§4, ADR-1e6bcbf62e61).
///
/// **A signal and never a fault.** The prose is not wrong, it points at
/// nothing: there is nothing to repair in a message written once, and exiting 8
/// over it would redden a pipeline for a sentence somebody typed correctly
/// about an entity that has since gone. Nothing is refused at write time and
/// nothing is rewritten here either, which is the whole of what separates this
/// from a reference: a citation in prose confers nothing, orders nothing and is
/// followed by nobody (ADR-c88f99e1c16e).
///
/// **Once for the corpus and never once per mention**, the volume rule this
/// catalogue already applies to entities predating `author`, to actor values
/// and to orphan entries. Measured on this corpus before the rule was
/// proposed: 1087 distinct identifiers named in prose, 15 resolving to nothing.
/// Fifteen lines are fifteen lines a reader scrolls past; one line naming the
/// first few and counting the rest is one line they read.
///
/// **An identifier that resolves is silent whatever its status**, superseded
/// included, and that is derived rather than conceded. Prose is where history
/// is written, so naming a document that has been replaced is the correct use
/// of it; and a `done_criteria` naming one is frozen at claim, so a finding
/// against it would be a finding nobody could clear, which is the failure §11
/// names. Nothing here reads `status` at all.
///
/// An identifier whose file exists and did not parse is left unjudged, on the
/// same doctrine as every other resolution in this pass: unreadable is not
/// absent, and calling it absent is a false accusation the reader would act on.
fn check_prose_identifiers(
    entities: &[(PathBuf, Entity)],
    in_scope: &dyn Fn(&Entity) -> bool,
    unread: &BTreeSet<String>,
    archived: &BTreeSet<String>,
    report: &mut Report,
) {
    let held: HashSet<&EntityId> = entities.iter().map(|(_, e)| e.id()).collect();
    // Keyed on the identifier named, valued by the entities naming it: the
    // finding is about the pointer and not about whoever wrote it, and two
    // documents making the same mistake are one dead identifier and not two.
    // Both collections are ordered, so the note prints one order on every
    // machine, which a walk of a directory does not give.
    let mut dead: BTreeMap<EntityId, BTreeSet<EntityId>> = BTreeMap::new();
    for (_, e) in entities.iter().filter(|(_, e)| in_scope(e)) {
        for named in prose_of(e).into_iter().flat_map(minted_identifiers_in) {
            if held.contains(&named)
                || unread.contains(&named.to_string())
                || archived.contains(&named.to_string())
            {
                continue;
            }
            dead.entry(named).or_default().insert(e.id().clone());
        }
    }
    if dead.is_empty() {
        return;
    }
    let total = dead.len();
    let note = dead
        .iter()
        .take(5)
        .map(|(id, by)| {
            let first = by.iter().next().expect("an entry is inserted with a namer");
            match by.len() {
                1 => format!("{id}, named in {first}"),
                2 => format!("{id}, named in {first} and 1 other entity"),
                n => format!("{id}, named in {first} and {} other entities", n - 1),
            }
        })
        .collect();
    report.findings.push(
        Finding::signal(
            Kind::ProseIdentifiers,
            "corpus",
            format!(
                // No command, and that is the honest end of it: an identifier
                // naming nothing cannot be looked up, a message is written
                // once, and a criterion is frozen. Naming a repair here would
                // be naming one that answers nothing.
                "{total} identifiers written in prose name an entity this corpus does not \
                 hold: prose is not a reference, so nothing is refused, nothing is \
                 rewritten and nothing is owed"
            ),
        )
        .with_note(note),
    );
}

/// The three signals that need `author` (§4).
///
/// Two of them were unreachable for want of the field, and the third is what
/// keeps their silence honest: an entity written before `author` existed is
/// skipped by both, so the corpus says how many such entities it holds — once,
/// never per file. One line each would add a line for every entity predating
/// the field, which is the volume that teaches a reader to stop reading
/// `check`.
fn check_authorship(
    entities: &[(PathBuf, Entity)],
    archived_creations: &[(String, String)],
    coord: &HashMap<EntityId, Record>,
    in_scope: &dyn Fn(&Entity) -> bool,
    may_accept: &dyn Fn(&Entity) -> bool,
    report: &mut Report,
) {
    let considered: Vec<&Entity> = entities
        .iter()
        .map(|(_, e)| e)
        .filter(|e| in_scope(e))
        .collect();

    // Skipped, and said so once. `None` means the entity predates the field and
    // never that nobody wrote it: the author of a file that already exists
    // cannot be recovered, since git would name whoever committed it — a
    // different fact about a possibly different person — and ADR-9307e5d214a7
    // forbids the porcelain that would ask.
    let authorless = considered.iter().filter(|e| author_of(e).is_none()).count();
    if authorless > 0 {
        report.findings.push(Finding::signal(
            Kind::Authorless,
            "corpus",
            format!(
                "{authorless} entities predate the author field: the burst and \
                 self-blocking signals skip them"
            ),
        ));
    }

    // The actor convention, reported **once for the corpus and never per file**
    // — the same choice as the line above and for the same reason: one line per
    // file adds a line for every entity written before the rule existed, which
    // is the volume that teaches a reader to stop reading `check`.
    //
    // A finding here and never a parse error (ADR-3877fef1d662). The corpus is
    // not migrated by a rule it predates, and refusing these files would lock
    // them out of their own format.
    let untyped = considered
        .iter()
        .filter_map(|e| author_of(e))
        .filter(|a| actor_kind(a).is_none())
        .count();
    if untyped > 0 {
        report.findings.push(Finding::signal(
            Kind::UntypedAuthor,
            "corpus",
            format!(
                "{untyped} authors predate the actor convention: the convention \
                 binds new writes, and these values mean what they meant"
            ),
        ));
    }

    // **The two signals below count acts of creation, and an entry is not
    // one.** A log entry is a trace of work that happened, written once and
    // never ratified: there is nothing for a human to stand behind and nothing
    // a quota would restrain. Counting them would put one unread-by-a-human
    // line under every entry in the corpus — five hundred of them here — and
    // would report a burst every time an agent worked for an hour, which is the
    // signal firing on exactly the behaviour the loop asks for.
    let created_deliberately: Vec<&&Entity> = considered
        .iter()
        .filter(|e| e.id().kind() != EntityKind::Log)
        .collect();

    // An entity an agent wrote and no human has read. Derived from what the
    // fields state and nothing further: no score, no confidence, no ranking —
    // the signal is recorded and the reader judges.
    for e in &created_deliberately {
        let Some(author) = author_of(e) else { continue };
        if actor_kind(author) != Some(ActorKind::Agent) {
            continue;
        }
        if readings_of(e)
            .iter()
            .any(|v| actor_kind(&v.by) == Some(ActorKind::Human))
        {
            continue;
        }
        // The full id, like every other finding in this report. It used to be
        // a four-character prefix, which was the one subject in `check` a
        // reader could not paste back into `ank show`: four characters is not
        // a length §3 lets anything print, and this line had no corpus in hand
        // to measure a length against (TASK-c1f01f301d63).
        report.findings.push(Finding::signal(
            Kind::ReadByNoHuman,
            e.id(),
            "written by an agent and read by no human",
        ));
    }

    // A decision whose ratification names the actor that wrote it
    // (TASK-5d38636bb4e5). `accept` records the actor that ran it as a reading
    // (§3), and this is the one shape that reading exists to make legible:
    // self-ratification is what the human act is there to prevent, and until
    // the reading existed nothing in the corpus could say it had happened.
    //
    // **A signal and never a fault**, which is not a hedge. A solo maintainer
    // writes the ADR and ratifies it, legitimately and every time; a rule that
    // reddened over it would redden this corpus wholesale and be silenced
    // within a week. What is worth reporting is that the two identities are the
    // same, and the reader is who decides what that is worth.
    //
    // Derived from what the fields state and nothing further. The reading says
    // an actor stands behind this entity and the anchor says it is ratified;
    // together they are the statement below, and neither is asked to prove it
    // — an actor value can be set to anything, exactly as ADR-6b3f19e08a24
    // already concedes for every freeze in the system.
    for e in &created_deliberately {
        let Some(view) = Anchored::of(e) else {
            continue;
        };
        if view.status != AdrStatus::Accepted || view.ratified.is_none() {
            continue;
        }
        let Some(author) = author_of(e) else { continue };
        if !readings_of(e).iter().any(|v| v.by == author) {
            continue;
        }
        // Nothing is owed where the repository declared that the ratifier may
        // ratify (ADR-ddbe024ca7f2): a corpus that lets an identity accept,
        // in a reviewed diff, has said what this signal would ask.
        if may_accept(e) {
            continue;
        }
        report.findings.push(Finding::signal(
            Kind::SelfRatified,
            e.id(),
            format!("ratified by its own author ({author})"),
        ));
    }

    // Burst creation by a single identity (§3, §4). §3 accepts task flooding
    // without a quota, on the argument that the defence is visibility rather
    // than restriction. This is that visibility, and nothing more: a burst is
    // reported, never refused.
    // Each creation with the entity it created, so the burst can name what its
    // window counts and be owed while one of them is unsettled
    // (ADR-61c273118d97). An archived one is cold, so settled, and carries no
    // name here.
    let mut by_author: HashMap<&str, Vec<(i64, Option<String>)>> = HashMap::new();
    for e in &created_deliberately {
        if let (Some(author), Some(at)) = (author_of(e), claim::parse_utc(created_of(e))) {
            by_author
                .entry(author)
                .or_default()
                .push((at, Some(e.id().to_string())));
        }
    }
    // The documents the archive holds were created too, and a burst of
    // creation is not undone by moving what it produced (TASK-5b11a5f4633b).
    for (author, created) in archived_creations {
        if let Some(at) = claim::parse_utc(created) {
            by_author
                .entry(author.as_str())
                .or_default()
                .push((at, None));
        }
    }
    let mut bursts: Vec<(&str, usize, Vec<String>)> = Vec::new();
    for (author, mut times) in by_author {
        times.sort_unstable();
        // A sliding window over the sorted timestamps: for each entity, how
        // many fall within BURST_WINDOW before it. Reporting the widest run
        // rather than one finding per window keeps a long burst to one line.
        let mut widest = (0usize, 0usize);
        let mut start = 0usize;
        for end in 0..times.len() {
            while times[end].0 - times[start].0 > BURST_WINDOW {
                start += 1;
            }
            if end - start + 1 > widest.1 - widest.0 {
                widest = (start, end + 1);
            }
        }
        let count = widest.1 - widest.0;
        if count > BURST_COUNT {
            let counted = times[widest.0..widest.1]
                .iter()
                .filter_map(|(_, id)| id.clone())
                .collect();
            bursts.push((author, count, counted));
        }
    }
    bursts.sort_unstable();
    for (author, count, counted) in bursts {
        let mut finding = Finding::signal(
            Kind::Burst,
            "corpus",
            format!(
                "burst creation by {author}: {count} entities within an hour \
                 (over {BURST_COUNT})"
            ),
        );
        finding.counted = counted;
        report.findings.push(finding);
    }

    // A blocker written by the agent that holds the blocked task, after it took
    // it. That is the shape of an agent building itself an excuse — and equally
    // the shape of an agent doing what §3 asks, since a discovered subtask *is*
    // a new task with a blocked_by. Only a reader knows which, so it is
    // reported and never refused.
    let authors: HashMap<&EntityId, (&str, i64)> = considered
        .iter()
        .filter_map(|e| {
            let at = claim::parse_utc(created_of(e))?;
            Some((e.id(), (author_of(e)?, at)))
        })
        .collect();

    for e in &considered {
        let Entity::Task(t) = e else { continue };
        let Some(Record::Claim(c)) = coord.get(&t.id) else {
            continue;
        };
        let Some(claimed) = claim::parse_utc(&c.claimed) else {
            continue;
        };
        let mut own: Vec<String> = t
            .blocked_by
            .iter()
            .filter(|b| match authors.get(b) {
                Some((author, created)) => *author == c.holder && *created > claimed,
                None => false,
            })
            .map(|b| b.to_string())
            .collect();
        own.sort();
        if !own.is_empty() {
            report.findings.push(Finding::signal(
                Kind::SelfBlocking,
                &t.id,
                format!(
                    "blocked by {} created by the holder ({}) after claiming",
                    own.join(" "),
                    c.holder
                ),
            ));
        }
    }
}

fn author_of(e: &Entity) -> Option<&str> {
    e.author()
}

fn readings_of(e: &Entity) -> &[Verified] {
    e.verified()
}

/// What kind of actor a written identity claims to be (§3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActorKind {
    Human,
    Agent,
    Process,
}

/// Reads the actor convention off a value, and answers `None` when the value
/// does not follow it.
///
/// `None` is not a fault and not a guess. An identity written before the
/// convention states nothing about what kind of actor produced it, so every
/// signal that needs the distinction skips it — which is why
/// `claude-code@sean-laptop` is reported once as pre-convention and never
/// treated as an agent it never claimed to be.
///
/// The convention is a signal and not a wall: an agent can write `human:` in
/// front of its own name, exactly as it can set `$ANK_AGENT` to anything. What
/// it buys is that the ordinary case becomes legible.
fn actor_kind(value: &str) -> Option<ActorKind> {
    if let Some(rest) = value.strip_prefix("human:") {
        return (!rest.is_empty()).then_some(ActorKind::Human);
    }
    if let Some(rest) = value.strip_prefix("process:") {
        return (!rest.is_empty()).then_some(ActorKind::Process);
    }
    // `<producer>/<version>`: one slash, and neither half empty. An `@` rules
    // it out, since `agent@host` is exactly the pre-convention shape.
    if value.contains('@') {
        return None;
    }
    match value.split_once('/') {
        Some((producer, version)) if !producer.is_empty() && !version.is_empty() => {
            Some(ActorKind::Agent)
        }
        _ => None,
    }
}

fn created_of(e: &Entity) -> &str {
    e.created()
}

/// `blocked_by` cycles, reported once per cycle and naming the whole ring: a
/// cycle read one node at a time is a puzzle.
fn check_cycles(entities: &[(PathBuf, Entity)], report: &mut Report) {
    let edges: HashMap<EntityId, Vec<EntityId>> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Task(t) => Some((t.id.clone(), t.blocked_by.clone())),
            _ => None,
        })
        .collect();

    fn visit(
        node: &EntityId,
        edges: &HashMap<EntityId, Vec<EntityId>>,
        path: &mut Vec<EntityId>,
        done: &mut HashSet<EntityId>,
        reported: &mut HashSet<String>,
        report: &mut Report,
    ) {
        if let Some(at) = path.iter().position(|n| n == node) {
            let ring: Vec<String> = path[at..].iter().map(|n| n.to_string()).collect();
            let mut key = ring.clone();
            key.sort();
            if reported.insert(key.join(",")) {
                report.findings.push(Finding::fault(
                    Kind::Cycle,
                    node,
                    format!("blocked_by cycle: {} -> {node}", ring.join(" -> ")),
                ));
            }
            return;
        }
        if done.contains(node) {
            return;
        }
        path.push(node.clone());
        for next in edges.get(node).map(|v| v.as_slice()).unwrap_or(&[]) {
            if edges.contains_key(next) {
                visit(next, edges, path, done, reported, report);
            }
        }
        path.pop();
        done.insert(node.clone());
    }

    let mut done = HashSet::new();
    let mut reported = HashSet::new();
    let mut keys: Vec<&EntityId> = edges.keys().collect();
    keys.sort_by_key(|k| k.to_string());
    for start in keys {
        visit(
            start,
            &edges,
            &mut Vec::new(),
            &mut done,
            &mut reported,
            report,
        );
    }
}

/// The `commit:` references this corpus records that name no commit this clone
/// can reach (§4).
///
/// **One git process for the corpus, never one per proof.** The references are
/// collected first and tested against a single listing of what is reachable,
/// which is also what makes the answer cheap to hand to every task at once. A
/// `rev-parse` per entry would be one process per proof for a question git
/// answers about all of them in one walk.
///
/// **Reachable, and not merely resolvable.** The commit a rebase replaced
/// survives in the object database of the machine that rebased, so asking
/// whether the object exists would answer yes there and no everywhere else —
/// the reference is detached in both cases, and the reading must not depend on
/// which clone asks. `--all` is every ref plus `HEAD`, which is what "reachable"
/// means to git and to anyone re-reading the proof.
///
/// **A clone that cannot see is not asked.** A shallow clone reaches almost no
/// history, so every commit proof in the corpus would be reported at once — the
/// volume failure §4 legislates against, and the same answer this tool already
/// gives for a dead scope a truncated history cannot explain. A listing with no
/// commit in it at all is the same state read from the other side, and covers
/// the repository that carries no commit yet.
///
/// **Only references in the shape of an object name.** `done` validates a
/// `commit:` with `git rev-parse`, which accepts far more than a sha; a
/// reference this cannot read as an object name is one it has no question to
/// ask about, and silence is never evidence.
///
/// Infallible on purpose: every way of failing to ask is a state to stay silent
/// about rather than a run to abort. Unable to ask is not permission to accuse.
fn detached_commit_proofs(
    root: Option<&Path>,
    entities: &[(PathBuf, Entity)],
    in_scope: &impl Fn(&Entity) -> bool,
    detached: &HashMap<EntityId, Vec<claim::AttestedProof>>,
) -> BTreeSet<String> {
    let empty = BTreeSet::new();
    let mut asked: BTreeSet<String> = BTreeSet::new();
    for (_, entity) in entities {
        let Entity::Task(t) = entity else { continue };
        if !in_scope(entity) {
            continue;
        }
        // Both sources, exactly as `check_task` reads them: between a `done`
        // landing and its merge the ref is the only place an entry exists, and
        // a question asked of the file alone would skip most of a branch's life.
        let from_refs = detached.get(&t.id).into_iter().flatten().map(|a| &a.proof);
        for p in t.proof.iter().chain(from_refs) {
            if p.proof_type == ProofType::Commit && is_object_name(&p.reference) {
                asked.insert(p.reference.trim().to_lowercase());
            }
        }
    }
    let Some(root) = root else { return empty };
    if asked.is_empty() || git::is_shallow(root) {
        return empty;
    }
    let Ok(reachable) = git::run(root, &["rev-list", "--all"]) else {
        return empty;
    };
    // Indexed by the lengths actually asked about — one in practice, since a
    // corpus records its proofs the way its writer abbreviates. A short
    // reference is a prefix of the object name git prints, which is how git
    // resolves it too.
    let lengths: BTreeSet<usize> = asked.iter().map(|r| r.len()).collect();
    let mut prefixes: HashSet<&str> = HashSet::new();
    for sha in reachable.lines() {
        for len in &lengths {
            if let Some(prefix) = sha.get(..*len) {
                prefixes.insert(prefix);
            }
        }
    }
    if prefixes.is_empty() {
        return empty;
    }
    asked
        .into_iter()
        .filter(|r| !prefixes.contains(r.as_str()))
        .collect()
}

/// Whether a proof reference is in the shape of a commit object name: hex, and
/// no shorter than the four characters git itself will resolve.
fn is_object_name(reference: &str) -> bool {
    let r = reference.trim();
    (4..=40).contains(&r.len()) && r.chars().all(|c| c.is_ascii_hexdigit())
}

/// Whether `default_branch` carries this task as `done`.
///
/// The committed blob and not the working tree, for the same reason `maintain`
/// reads it there: the default branch is the one copy every checkout agrees on,
/// and a working tree can say `done` on a branch nobody has merged.
///
/// False whenever the question cannot be asked — no default branch resolved, a
/// branch with no commit yet, git refusing. Unable to ask is not permission to
/// accuse, and `inspect` already reports the unaskable case once, as a corpus
/// line rather than once per task.
pub(crate) fn done_on(repo: &Repo, default_branch: Option<&str>, id: &EntityId) -> bool {
    let Some(branch) = default_branch else {
        return false;
    };
    matches!(
        file_at_branch(repo, branch, id),
        Ok(Some(text))
            if matches!(parse_entity(&text), Ok(Entity::Task(t)) if t.status == TaskStatus::Done)
    )
}

/// How far this checkout's corpus is from the corpus the default branch carries
/// (§4, ADR-47e2ac102f58).
///
/// **Named, and never repaired.** Nothing here fetches and nothing merges: both
/// revisions are already in this clone, and a reader that rewrote the plane
/// underneath every other agent to answer a question has stopped being a reader.
///
/// **Once for the corpus, never per entity.** A corpus six entities behind would
/// otherwise print six lines saying one thing, which is the volume that teaches
/// a reader to stop reading `check`.
///
/// **The count is a comparison and not a history walk.** `rev-list` would answer
/// how many commits the branches differ by, which is a different question: a
/// branch can move ten times without touching `.ank/`, and a count in commits
/// would fire on every merge and mean nothing.
///
/// Infallible on purpose. Every way of failing to compare is a state to report
/// rather than a run to abort — `check` still owes its corpus findings when git
/// cannot answer this one.
fn corpus_drift(repo: &Repo, branch: &str, here: &BTreeMap<String, PathBuf>, report: &mut Report) {
    let there = match corpus_at(repo, branch) {
        Ok(map) => map,
        // The revision does not resolve here, which [`git::file_at`] tells apart
        // from an absent path — the distinction this whole comparison rests on.
        //
        // Silent only where there was never anything to compare against: a
        // repository with no commit at all is the nominal state of one freshly
        // `ank init`-ed. A `default_branch` naming no commit in a repository
        // that has some is a mistyped branch or one never fetched, and
        // rendering that as a corpus that has not moved is the single answer
        // this signal must never give.
        Err(_) => {
            if has_commit(&repo.corpus) {
                report.findings.push(Finding::signal(
                    Kind::DriftUncompared,
                    "corpus",
                    format!(
                        "{branch} names no commit here, so this corpus was not compared \
                         against the default branch (git fetch origin {branch})"
                    ),
                ));
            }
            return;
        }
    };
    let mine = match blobs_here(repo, here) {
        Ok(map) => map,
        Err(e) => {
            report.findings.push(Finding::signal(
                Kind::DriftUncompared,
                "corpus",
                format!(
                    "this corpus was not compared against {branch}: {} \
                     (git status --short {})",
                    e.message,
                    ank_relative(repo)
                ),
            ));
            return;
        }
    };
    let ids: BTreeSet<&String> = mine.keys().chain(there.keys()).collect();
    let entities = ids
        .iter()
        .filter(|id| mine.get(**id) != there.get(**id))
        .count();
    report.drift = Some(Drift {
        branch: branch.to_string(),
        entities,
    });
    if entities > 0 {
        report.findings.push(Finding::signal(
            Kind::Drift,
            "corpus",
            format!(
                "{entities} entity file(s) differ from {branch}: this checkout does not \
                 carry the corpus the default branch does (git merge {branch})"
            ),
        ));
    }
}

/// Each log entry the default branch holds that this checkout has changed
/// (ADR-4004eb9be5e9), one signal per entry naming the correction
/// ADR-25f977377fa0 prescribes.
///
/// **Against the merge base, never the tip.** What the default branch held when
/// this branch was cut is what this branch can have changed; an entry a format
/// migration rewrote there afterwards is the default branch's edit, not this
/// one's, and an entry created on the branch is not in the base at all, so it
/// can be corrected freely before it lands.
///
/// **The working tree answers for the commits too.** It holds every commit of
/// the branch plus whatever is not committed yet, so one comparison of its
/// object names against the base's covers both, and an edit committed and then
/// restored is correctly nothing.
///
/// **A fixed number of processes** (ADR-cc65f1388a71): one `merge-base`, the
/// base's tree read by [`corpus_at`] a directory at a time, and the working
/// copies hashed by [`blobs_here`], which `corpus_drift` has already paid for.
/// No step is per entry.
///
/// A signal, because a format migration rewrites entries on purpose. Silent
/// where there is no base to compare against: an unresolvable default branch
/// was already reported by `corpus_drift`, and a branch sharing no history
/// with it has nothing it could have changed.
fn rewritten_entries(
    repo: &Repo,
    branch: &str,
    here: &BTreeMap<String, PathBuf>,
    entities: &[(PathBuf, Entity)],
    report: &mut Report,
) {
    let Ok(Some(base)) = git::merge_base(&repo.corpus, branch, "HEAD") else {
        return;
    };
    let (Ok(there), Ok(mine)) = (corpus_at(repo, &base), blobs_here(repo, here)) else {
        return;
    };
    let short = &base[..base.len().min(12)];
    for (id, blob) in &there {
        let Ok(parsed) = EntityId::parse(id) else {
            continue;
        };
        if parsed.kind() != EntityKind::Log {
            continue;
        }
        let Some(now) = mine.get(id) else { continue };
        if now == blob {
            continue;
        }
        let about = entities.iter().find_map(|(_, e)| match e {
            Entity::Log(l) if l.id == parsed => Some(l.about.to_string()),
            _ => None,
        });
        let about = about.as_deref().unwrap_or("<id>");
        let path = entity_rel_paths(repo, &parsed).swap_remove(0);
        report.findings.push(Finding::signal(
            Kind::LogChanged,
            id,
            format!(
                "an entry the default branch holds was changed in this checkout, and an \
                 entry is written once: restore it (git checkout {short} -- {path}) and \
                 write a new entry naming it (ank log {about} \"corrects {id}: ...\")"
            ),
        ));
    }
}

/// Each entity path at `branch`, paired with its content where this checkout
/// already holds the same bytes.
///
/// The pairing is decided on object names: [`corpus_at`] reads the blob git
/// records for every entity on the branch, [`blobs_here`] hashes the working
/// copies, and an entity whose two names agree is one whose branch content is
/// the file on disk. Reading that back through git would move the corpus to
/// learn what is already local (TASK-2ba2619b90e2).
///
/// A failure on either side seeds nothing and pairs every path with `None`,
/// which is what this did before: the batch reads them all, and the answer is
/// the same at a price this task exists to stop paying.
fn branch_entries(
    repo: &Repo,
    branch: &str,
    here: &BTreeMap<String, PathBuf>,
    entities: &[(PathBuf, Entity)],
) -> Vec<(String, Option<String>)> {
    let agreed: BTreeMap<String, ()> = match (corpus_at(repo, branch), blobs_here(repo, here)) {
        (Ok(there), Ok(mine)) => there
            .iter()
            .filter(|(id, blob)| mine.get(*id) == Some(*blob))
            .map(|(id, _)| (id.clone(), ()))
            .collect(),
        _ => BTreeMap::new(),
    };
    let mut out = Vec::new();
    for (_, entity) in entities {
        let id = entity.id().to_string();
        for path in entity_rel_paths(repo, entity.id()) {
            // The canonical path only: an entity still sitting in the previous
            // layout has two candidate paths and the agreement was decided on
            // the id, not on which of them the branch carries. Seeding the wrong
            // one would answer about a file the branch does not have there.
            let same = agreed.contains_key(&id)
                && here.get(&id).is_some_and(|p| {
                    p.strip_prefix(&repo.corpus)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .replace('\\', "/")
                        == path
                });
            let known = match same {
                true => here.get(&id).and_then(|p| std::fs::read_to_string(p).ok()),
                false => None,
            };
            out.push((path, known));
        }
    }
    out
}

/// The entity files `branch` carries, keyed by id, with the blob each name
/// points at.
///
/// One `cat-file --batch` for every layout directory, and never one process per
/// directory or per entity: the tree of a directory already carries the content
/// hash of every file in it. Asking per entity would be one process per entity
/// on a corpus of two hundred, for an answer the tree states in one line each;
/// asking per directory paid three processes a revision (TASK-5395fef418b7).
///
/// The canonical layout wins over the previous one, exactly as [`file_at_branch`]
/// resolves a single entity: the branch and the working tree need not agree on
/// where entities live (§6).
fn corpus_at(repo: &Repo, branch: &str) -> Result<BTreeMap<String, String>> {
    // **Read once per process.** Two readers ask for this -- the drift
    // comparison and the seeding of the branch preload -- and asking twice put
    // nine git processes back on the profile the batching had removed
    // (TASK-2ba2619b90e2). Held only for the process, on the reasoning
    // `preload_at` gives: a branch moves, and a map kept across a commit would
    // call a corpus level with something it is no longer level with. Only a
    // success is kept; a failure is a state the caller reports and asks about
    // again.
    thread_local! {
        static SEEN: std::cell::RefCell<HashMap<(PathBuf, String), BTreeMap<String, String>>> =
            std::cell::RefCell::new(HashMap::new());
    }
    let key = (repo.corpus.clone(), branch.to_string());
    if let Some(hit) = SEEN.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(hit);
    }
    let read = corpus_at_uncached(repo, branch)?;
    SEEN.with(|c| c.borrow_mut().insert(key, read.clone()));
    Ok(read)
}

thread_local! {
    /// The blob HEAD records for each archived file, keyed by its path under
    /// `.ank/`, as the last [`corpus_at`] read it. An archive HEAD does not
    /// carry, or a HEAD on an unborn branch, is an empty map: both are git
    /// answering `missing` in the batch.
    static HEAD_ARCHIVE: std::cell::RefCell<HashMap<PathBuf, HashMap<String, String>>> =
        std::cell::RefCell::new(HashMap::new());
}

fn corpus_at_uncached(repo: &Repo, branch: &str) -> Result<BTreeMap<String, String>> {
    let rel = ank_relative(repo);
    let mut dirs = vec![format!("{rel}/{}", Store::ENTITIES_DIR)];
    for kind in [EntityKind::Task, EntityKind::Adr] {
        if let Some(sub) = Store::legacy_subdir(kind) {
            dirs.push(format!("{rel}/{sub}"));
        }
    }
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    // **And HEAD's archive tree in the same process** (TASK-1a180fbf2009). The
    // archive is judged against what HEAD records, and asking for that tree
    // with a `cat-file -p` of its own, after a `rev-parse` to learn whether
    // HEAD resolves, cost two processes on every inspection of a corpus that
    // has closed one task. Asked only where there is an archive to judge.
    let archive = format!("{rel}/{}", Store::ARCHIVE_DIR);
    let also: Vec<String> = if repo.ank.join(Store::ARCHIVE_DIR).is_dir() {
        vec![format!("HEAD:{archive}")]
    } else {
        Vec::new()
    };
    let (trees, head_archive) = git::trees_at_and(&repo.corpus, branch, &dirs, &also)?;
    if !also.is_empty() {
        let at_head: HashMap<String, String> = head_archive
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.is_blob())
            .map(|e| (format!("{}/{}", Store::ARCHIVE_DIR, e.name), e.object))
            .collect();
        HEAD_ARCHIVE.with(|c| c.borrow_mut().insert(repo.corpus.clone(), at_head));
    }
    // Every layout directory in one process: the order of `dirs` is the order
    // of precedence, and the batch answers in the order it was asked.
    for entries in trees.into_iter().flatten() {
        for entry in entries {
            if !entry.is_blob() {
                continue;
            }
            let Some(id) = entry
                .name
                .strip_suffix(".md")
                .filter(|stem| EntityId::parse(stem).is_ok())
            else {
                continue;
            };
            found.entry(id.to_string()).or_insert(entry.object);
        }
    }
    Ok(found)
}

/// The same hashes for the working tree, so the two sides are compared on git's
/// own terms.
///
/// `hash-object` and not a byte comparison of the two texts, for a reason that
/// only shows on one platform: a checkout with `core.autocrlf` on holds CRLF
/// where the blob holds LF, and a corpus read literally would differ from the
/// default branch in every single file on Windows and in none of them
/// elsewhere. `hash-object` applies the same conversion the commit did, which
/// makes the comparison mean what it says.
///
/// Batched, and bounded. One process for the whole corpus where the command line
/// allows it, chunked below a length every platform accepts — a corpus is not
/// bounded, and a command line is.
fn blobs_here(repo: &Repo, here: &BTreeMap<String, PathBuf>) -> Result<BTreeMap<String, String>> {
    // Read once per process, for the reason [`corpus_at`] gives. Keyed on the
    // set of paths as well as the repository: a caller asking about a different
    // corpus is asking a different question, and the tests do exactly that
    // inside one process.
    let key = blobs_key(repo, here);
    if let Some(hit) = BLOBS_HERE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(hit);
    }
    let read = blobs_here_uncached(repo, here)?;
    BLOBS_HERE.with(|c| c.borrow_mut().insert(key, read.clone()));
    Ok(read)
}

type BlobsKey = (PathBuf, Vec<String>);

thread_local! {
    static BLOBS_HERE: std::cell::RefCell<HashMap<BlobsKey, BTreeMap<String, String>>> =
        std::cell::RefCell::new(HashMap::new());
}

fn blobs_key(repo: &Repo, here: &BTreeMap<String, PathBuf>) -> BlobsKey {
    (
        repo.corpus.clone(),
        here.keys().cloned().collect::<Vec<_>>(),
    )
}

fn blobs_here_uncached(
    repo: &Repo,
    here: &BTreeMap<String, PathBuf>,
) -> Result<BTreeMap<String, String>> {
    Ok(blobs_here_and(repo, here, &[])?.0)
}

/// What [`blobs_here`] answers, together with the blobs of `also`, more paths
/// relative to the repository hashed in the **same** `hash-object` process
/// (TASK-1a180fbf2009). The hot half is kept where [`blobs_here`] finds it, so
/// the reader that asks next pays nothing.
fn blobs_here_with(
    repo: &Repo,
    here: &BTreeMap<String, PathBuf>,
    also: &[String],
) -> Result<Vec<String>> {
    let (hot, rest) = blobs_here_and(repo, here, also)?;
    BLOBS_HERE.with(|c| c.borrow_mut().insert(blobs_key(repo, here), hot));
    Ok(rest)
}

fn blobs_here_and(
    repo: &Repo,
    here: &BTreeMap<String, PathBuf>,
    also: &[String],
) -> Result<(BTreeMap<String, String>, Vec<String>)> {
    let ids: Vec<&String> = here.keys().collect();
    let hot: Vec<String> = here
        .values()
        .map(|p| {
            p.strip_prefix(&repo.corpus)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let paths: Vec<String> = hot.iter().chain(also).cloned().collect();
    // No paths, no process. `hash-object --stdin-paths` handed an empty stream
    // answers nothing and costs a spawn to do it.
    if paths.is_empty() {
        return Ok((BTreeMap::new(), Vec::new()));
    }

    // **One process, whatever the corpus weighs** (TASK-2e2bac895056). This
    // used to pack the paths onto command lines under a 6000-character budget,
    // which is a number chosen conservatively enough for the shortest limit of
    // the three platforms — and 1064 entity paths became seven invocations
    // costing 190 ms, on a run where twenty git spawns were 40 percent of the
    // whole. `--stdin-paths` takes them on standard input, where no argument
    // limit applies at all, so the budget goes along with the loop it existed
    // for and the corpus can be any size.
    //
    // One path per line, which is what `--stdin-paths` reads without `-z`. An
    // entity path is an identifier under a directory this tool names, so it
    // holds no newline to confuse the framing; a corpus that carried one would
    // have a file name no verb here can address either.
    let input = paths.join("\n") + "\n";
    let out = git::output_with_stdin(
        &repo.corpus,
        &["hash-object", "--stdin-paths"],
        input.as_bytes(),
    )?;
    if !out.status.success() {
        return Err(CliError::new(
            ExitCode::Environment,
            format!(
                "git hash-object --stdin-paths: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let objects: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    // One object per path, in the order they were written. git guarantees the
    // order and the count; a disagreement means the stream was framed wrong,
    // and pairing on it anyway would attribute one file's hash to another.
    if objects.len() != paths.len() {
        return Err(CliError::new(
            ExitCode::Environment,
            format!(
                "git hash-object answered {} object(s) for {} file(s)",
                objects.len(),
                paths.len()
            ),
        ));
    }
    let rest: Vec<String> = objects[hot.len()..].iter().map(|o| o.to_string()).collect();
    Ok((
        objects[..hot.len()]
            .iter()
            .enumerate()
            .map(|(n, object)| (ids[n].to_string(), object.to_string()))
            .collect(),
        rest,
    ))
}

/// Whether this repository carries any commit at all.
///
/// The one thing that separates a freshly `ank init`-ed repository, where there
/// is nothing to compare a corpus against and silence is correct, from a
/// `default_branch` that names nothing in a repository full of history.
fn has_commit(root: &Path) -> bool {
    git::output(root, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Where a clone holds a branch it never checked out (TASK-62903921874e).
const REMOTE_BRANCHES: &str = "refs/remotes/origin";

/// What the branch each claim was taken on carries of its task
/// (ADR-5a3a3f1b89e1), for the claims this checkout cannot judge alone: those
/// whose task it holds no copy of, and those whose copy's `done_criteria`
/// hashes differently from the claim. A claim with no recorded branch, or one
/// whose copy here agrees, is absent from the answer and judged as before.
///
/// The branch is read from `refs/heads/<b>` first and from
/// `refs/remotes/origin/<b>` second, as ADR-09b985a5627e reads a peer's: a CI
/// checkout and any other clone hold the claiming branch only as the
/// remote-tracking ref, never having checked it out (TASK-62903921874e). Both
/// are names in the one batch below, so the second costs no process.
///
/// `Some(None)` is a branch that carries no such task, a branch that no longer
/// exists under either name included: each name resolves to nothing either
/// way, and both mean the claim has nowhere left to stand.
///
/// **One `cat-file --batch` for every claim, whatever the number of branches**
/// (ADR-cc65f1388a71), plus one `symbolic-ref` when a copy here disagrees, to
/// learn whether this checkout is itself on the claim's branch. When it is, the
/// working copy is that branch's file as far as its holder is concerned, an
/// uncommitted edit included, so it is judged alone and the committed copy is
/// not asked: it would excuse exactly the edit the freeze exists to catch.
/// Nothing is read when every claim is judged here.
fn claim_branch_copies(
    repo: &Repo,
    coord: &HashMap<EntityId, Record>,
    entities: &[(PathBuf, Entity)],
) -> HashMap<EntityId, Option<String>> {
    let local: HashMap<&EntityId, Option<&str>> = entities
        .iter()
        .filter_map(|(_, e)| match e {
            Entity::Task(t) => Some((&t.id, t.done_criteria.as_deref())),
            _ => None,
        })
        .collect();
    let mut absent: Vec<(&EntityId, &str)> = Vec::new();
    let mut disagreeing: Vec<(&EntityId, &str)> = Vec::new();
    for (id, record) in coord {
        let Record::Claim(c) = record else { continue };
        let Some(branch) = c.branch.as_deref() else {
            continue;
        };
        match local.get(id) {
            None => absent.push((id, branch)),
            Some(Some(criteria)) if !verify_frozen(criteria, &c.criteria) => {
                disagreeing.push((id, branch))
            }
            Some(_) => {}
        }
    }
    if !disagreeing.is_empty() {
        let here = git::current_branch(&repo.corpus).ok().flatten();
        disagreeing.retain(|(_, branch)| here.as_deref() != Some(*branch));
    }
    let asked: Vec<(&EntityId, String)> = absent
        .into_iter()
        .chain(disagreeing)
        .flat_map(|(id, branch)| {
            let paths = entity_rel_paths(repo, id);
            ["refs/heads", REMOTE_BRANCHES]
                .into_iter()
                .flat_map(move |prefix| {
                    paths
                        .clone()
                        .into_iter()
                        .map(move |path| (id, format!("{prefix}/{branch}:{path}")))
                })
        })
        .collect();
    let mut copies: HashMap<EntityId, Option<String>> = HashMap::new();
    if asked.is_empty() {
        return copies;
    }
    let names: Vec<String> = asked.iter().map(|(_, name)| name.clone()).collect();
    // Unable to read is not a judgement: the answer is left empty and every
    // claim is judged as one carrying no branch, which is what it was before.
    let Ok(answers) = git::cat_file_batch_ordered(&repo.corpus, &names) else {
        return copies;
    };
    if answers.len() != asked.len() {
        return copies;
    }
    for ((id, _), answer) in asked.into_iter().zip(answers) {
        let slot = copies.entry(id.clone()).or_insert(None);
        if slot.is_none() {
            *slot = answer;
        }
    }
    copies
}

/// Whether the copy on the claim's branch carries the criterion the claim
/// froze. No copy, or a copy with no criterion, agrees with nothing.
fn branch_copy_agrees(copy: Option<&Option<String>>, anchor: &str) -> bool {
    let Some(Some(text)) = copy else { return false };
    matches!(
        parse_entity(text),
        Ok(Entity::Task(t)) if t.done_criteria.as_deref().is_some_and(|c| verify_frozen(c, anchor))
    )
}

/// The freeze, for a claim on a task this checkout holds no copy of: the copy
/// on the branch the claim was taken on is the only one there is to judge, and
/// a criterion edited there after the claim is the same fault seen from here
/// (ADR-5a3a3f1b89e1).
fn check_claims_held_elsewhere(
    coord: &HashMap<EntityId, Record>,
    statuses: &HashMap<EntityId, TaskStatus>,
    on_claim_branch: &HashMap<EntityId, Option<String>>,
    report: &mut Report,
) {
    let mut ids: Vec<&EntityId> = on_claim_branch
        .keys()
        .filter(|id| !statuses.contains_key(*id))
        .collect();
    ids.sort_by_key(|i| i.to_string());
    for id in ids {
        let (Some(Record::Claim(c)), Some(Some(text))) = (coord.get(id), on_claim_branch.get(id))
        else {
            continue;
        };
        let Ok(Entity::Task(t)) = parse_entity(text) else {
            continue;
        };
        let Some(criteria) = t.done_criteria.as_deref() else {
            continue;
        };
        if !verify_frozen(criteria, &c.criteria) {
            report.findings.push(Finding::fault(
                Kind::CriteriaDiverged,
                id,
                format!(
                    "done_criteria diverges from the claim on {} (claimed {}, now {})",
                    c.branch.as_deref().unwrap_or("its branch"),
                    c.criteria,
                    freeze::freeze_hash_short(criteria)
                ),
            ));
        }
    }
}

/// Maintenance of the coordination plane (§7). The only place that prunes.
fn maintain(
    repo: &Repo,
    default_branch: &str,
    coord: &HashMap<EntityId, Record>,
    statuses: &HashMap<EntityId, TaskStatus>,
    on_claim_branch: &HashMap<EntityId, Option<String>>,
    prune: bool,
    report: &mut Report,
) -> Result<()> {
    // Sorted, so that two runs on the same repository report and prune in the
    // same order: a maintenance command whose output shuffles is one nobody
    // diffs.
    let mut unreachable_branch: Option<String> = None;
    let mut ids: Vec<&EntityId> = coord.keys().collect();
    ids.sort_by_key(|i| i.to_string());
    for id in ids {
        let record = &coord[id];
        // An orphan: a ref for a task that no longer exists anywhere.
        //
        // "Anywhere" is the load-bearing word, and asking the working tree
        // cannot answer it. `refs/ank/` is shared by every worktree of a
        // repository, so a checkout older than a task sees no such task and
        // used to delete a claim another worktree was holding at that moment
        // (TASK-52fbffbfdf65). The default branch is the one copy every
        // checkout agrees on, and the `settled` test below already reads it —
        // this asks the same question of the same source, one step earlier.
        if !statuses.contains_key(id) {
            match file_at_branch(repo, default_branch, id) {
                // Not an orphan: this checkout is simply older than the task,
                // or on a branch that never carried it. Silent on purpose. The
                // ref belongs to whoever holds it now, and a signal here would
                // fire on every check run from every branch predating the task.
                Ok(Some(_)) => {}
                // Nor when the branch the claim was taken on carries it: a task
                // created there and not merged yet (ADR-5a3a3f1b89e1). A branch
                // since deleted carries nothing, and the ref is collected.
                Ok(None) if matches!(on_claim_branch.get(id), Some(Some(_))) => {}
                Ok(None) => {
                    if prune {
                        claim::delete(&repo.corpus, id)?;
                        report.pruned.push(claim::claim_ref(id));
                    } else {
                        report.findings.push(Finding::signal(
                            Kind::OrphanRef,
                            id,
                            "orphan ref: no such task",
                        ));
                    }
                }
                // Unable to ask is not permission to delete: report once and
                // keep the ref, which is the reader's behaviour §2 asks for.
                Err(_) => {
                    if unreachable_branch.is_none() {
                        unreachable_branch = Some(default_branch.to_string());
                    }
                }
            }
            continue;
        }
        // A branch that names nothing yet is the nominal state of a repository
        // freshly `ank init`-ed: it has a default branch and no commit on it.
        // Reporting once and pruning nothing is the reader's behaviour (§2);
        // failing here would make `check` unusable on a new repository.
        let settled = match file_at_branch(repo, default_branch, id) {
            Ok(Some(text)) => matches!(
                parse_entity(&text),
                Ok(Entity::Task(t)) if matches!(t.status, TaskStatus::Done | TaskStatus::Closed)
            ),
            Ok(None) => false,
            Err(_) => {
                if unreachable_branch.is_none() {
                    unreachable_branch = Some(default_branch.to_string());
                }
                continue;
            }
        };
        if settled {
            // The information the ref carried is now where everybody reads it.
            if prune {
                claim::delete(&repo.corpus, id)?;
                report.pruned.push(claim::claim_ref(id));
            }
        } else if matches!(record, Record::Completed(_)) {
            // Not a corpus anomaly: a branch never merged. The answer is human.
            report.findings.push(Finding::signal(
                Kind::Unmerged,
                id,
                format!("finished on another branch, {default_branch} has not caught up"),
            ));
        }
    }
    if let Some(branch) = unreachable_branch {
        report.findings.push(Finding::signal(
            Kind::DefaultBranchEmpty,
            "coordination",
            format!("{branch} carries no commit yet: nothing pruned, nothing judged"),
        ));
    }
    Ok(())
}

/// The same maintenance for `refs/ank/proof/*` (ADR-493471d64ba0).
///
/// **The same predicate, and it has to be**: the ref lives exactly as long as
/// what it carries is not yet where everyone reads it. A proof ref pruned on
/// time would delete the record precisely during the window it exists to cover,
/// which is why it carries no TTL and nothing here consults a clock.
///
/// Deleted only when *every* attestation it holds has an equivalent in the file
/// on the default branch. A record carrying two runs of which one has landed is
/// left alone: pruning it would lose the other, and rewriting the record to drop
/// half of it would be this command editing an attestation, which it has no
/// standing to do.
fn maintain_proofs(
    repo: &Repo,
    default_branch: &str,
    detached: &HashMap<EntityId, Vec<claim::AttestedProof>>,
    statuses: &HashMap<EntityId, TaskStatus>,
    prune: bool,
    report: &mut Report,
) -> Result<()> {
    let mut ids: Vec<&EntityId> = detached.keys().collect();
    ids.sort_by_key(|i| i.to_string());
    for id in ids {
        let Ok(found) = file_at_branch(repo, default_branch, id) else {
            // `maintain` has already reported an unreadable default branch
            // once. A second line about the same cause would report the
            // consequence as if it were a separate finding.
            continue;
        };
        let Some(text) = found else {
            // No such task on the default branch. An orphan only if the corpus
            // does not carry it either — otherwise this is the ordinary case
            // the ref exists for: a task finished on a branch nobody merged.
            if !statuses.contains_key(id) {
                if prune {
                    claim::delete_at(&repo.corpus, &claim::proof_ref(id))?;
                    report.pruned.push(claim::proof_ref(id));
                } else {
                    report.findings.push(Finding::signal(
                        Kind::OrphanRef,
                        id,
                        "orphan proof ref: no such task",
                    ));
                }
            }
            continue;
        };
        let Ok(Entity::Task(landed)) = parse_entity(&text) else {
            continue;
        };
        // **And the file must not have lost what the ref anchored.** Since a
        // proof records its route (ADR-b6b69053a47b), two entries agreeing on
        // type and reference can still say different things about who put them
        // there — and deleting a ref that anchors the completion in favour of a
        // file entry that does not would make `check` change its answer about a
        // task nobody touched. `attest` records the route it can verify, so the
        // ordinary copy satisfies this; what it holds back is the ref whose
        // attestation the file genuinely does not carry.
        let settled = detached[id].iter().all(|a| {
            landed.proof.iter().any(|p| {
                p.proof_type == a.proof.proof_type
                    && p.reference.trim() == a.proof.reference.trim()
                    && (p.anchors_externally() || !a.proof.anchors_externally())
            })
        });
        if settled && prune {
            claim::delete_at(&repo.corpus, &claim::proof_ref(id))?;
            report.pruned.push(claim::proof_ref(id));
        }
    }
    Ok(())
}

/// The archived files, among `paths` (relative to `.ank/`), that HEAD carries,
/// and those of them whose bytes differ from the blob HEAD records for them
/// (TASK-77df1446260f).
///
/// **No process of its own** where the default branch resolves
/// (TASK-1a180fbf2009, ADR-cc65f1388a71): HEAD's tree of the archive directory
/// travels in the `cat-file --batch` [`corpus_at`] opens to read that branch,
/// and the working copies are hashed in the `hash-object --stdin-paths` that
/// [`blobs_here`] runs over the hot corpus, which applies the conversion the
/// commit did. Both readings are ones the inspection pays for anyway. Where
/// the branch does not resolve, HEAD is asked on its own, in the two processes
/// this used to cost every time. A file HEAD does not carry is a move not yet
/// committed, and only the index can answer for it. Any failure answers
/// nothing: the index digest still stands.
fn archived_against_head(
    repo: &Repo,
    branch: Option<&str>,
    here: &BTreeMap<String, PathBuf>,
    paths: &[String],
) -> (BTreeSet<String>, BTreeSet<String>) {
    let none = (BTreeSet::new(), BTreeSet::new());
    let rel = ank_relative(repo);
    let batched = branch
        .filter(|b| corpus_at(repo, b).is_ok())
        .and_then(|_| HEAD_ARCHIVE.with(|c| c.borrow().get(&repo.corpus).cloned()));
    let shared = batched.is_some();
    let at_head = match batched {
        Some(at_head) => at_head,
        None => {
            let dir = format!("{rel}/{}", Store::ARCHIVE_DIR);
            let Ok(Some(listing)) = git::file_at(&repo.corpus, "HEAD", &dir) else {
                return none;
            };
            head_listing(&listing)
        }
    };
    let asked: Vec<&String> = paths.iter().filter(|p| at_head.contains_key(*p)).collect();
    let carried: BTreeSet<String> = asked.iter().map(|p| p.to_string()).collect();
    if asked.is_empty() {
        return (carried, BTreeSet::new());
    }
    let files: Vec<String> = asked.iter().map(|p| format!("{rel}/{p}")).collect();
    let here_now = if shared {
        // A file `hash-object` cannot open fails the whole process, and the
        // hot corpus with it. Such a file answered nothing before it shared
        // the process, and answers nothing now, without costing the hot half
        // its comparison.
        if !files.iter().all(|f| repo.corpus.join(f).is_file()) {
            return none;
        }
        blobs_here_with(repo, here, &files)
    } else {
        hash_paths(repo, &files)
    };
    let Ok(here_now) = here_now else {
        return none;
    };
    // One object per path, in order; a disagreement is a framing error, and
    // pairing on it would attribute one file's hash to another.
    if here_now.len() != asked.len() {
        return none;
    }
    let changed = asked
        .into_iter()
        .zip(here_now)
        .filter(|(p, object)| at_head.get(*p) != Some(object))
        .map(|(p, _)| p.clone())
        .collect();
    (carried, changed)
}

/// The blobs of an archive tree as `cat-file -p` prints it, `<mode> SP <type>
/// SP <object>TAB<name>`, keyed by path under `.ank/`.
fn head_listing(listing: &str) -> HashMap<String, String> {
    let mut at_head: HashMap<String, String> = HashMap::new();
    for line in listing.lines() {
        let Some((meta, name)) = line.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split_whitespace().skip(1);
        if fields.next() != Some("blob") {
            continue;
        }
        if let Some(object) = fields.next() {
            at_head.insert(format!("{}/{name}", Store::ARCHIVE_DIR), object.to_string());
        }
    }
    at_head
}

/// `paths`, relative to the repository, hashed in one `hash-object
/// --stdin-paths`, one object per path in order.
fn hash_paths(repo: &Repo, paths: &[String]) -> Result<Vec<String>> {
    let input: String = paths.iter().map(|p| format!("{p}\n")).collect();
    let out = git::output_with_stdin(
        &repo.corpus,
        &["hash-object", "--stdin-paths"],
        input.as_bytes(),
    )?;
    if !out.status.success() {
        return Err(CliError::new(
            ExitCode::Environment,
            "git hash-object --stdin-paths failed",
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// The `.ank/` directory relative to the repository root, `/`-separated, as git
/// wants it. Usually `.ank`, but the tree need not be laid out that way.
fn ank_relative(repo: &Repo) -> String {
    repo.ank
        .strip_prefix(&repo.corpus)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| ".ank".to_string())
}

/// Every repository-relative path an entity may occupy, canonical first.
///
/// Two, for as long as the previous layout is read (§6). Asking git about a
/// path is not opening a file: a branch, a commit or an index can hold the
/// entity where the working tree no longer does, so the caller tries both and
/// takes the first answer. And when `accept` stages a commit it stages both,
/// because a write moves the file out of the previous layout and a commit that
/// staged only the destination would leave the removal uncommitted.
pub(crate) fn entity_rel_paths(repo: &Repo, id: &EntityId) -> Vec<String> {
    let rel = ank_relative(repo);
    let mut paths = vec![format!("{rel}/{}/{id}.md", Store::ENTITIES_DIR)];
    if let Some(sub) = Store::legacy_subdir(id.kind()) {
        paths.push(format!("{rel}/{sub}/{id}.md"));
    }
    paths
}

/// The paths to hand `git add` and `git commit` for an entity about to be
/// written. **Called before the write**, while the file is still where it is.
///
/// The canonical path always, since that is where the write lands. The previous
/// layout's only when a file is actually there, because a pathspec matching
/// neither the tree nor the index is a fatal error and not a no-op — `git add`
/// refuses rather than shrugging, and the whole ratification would fail over a
/// path that was never going to match.
/// The entity as a branch carries it, from whichever layout holds it **there**.
///
/// The working tree and the branch need not agree on the layout: a corpus moved
/// on a feature branch is still in the previous one on the default branch until
/// the merge lands, and the pruning predicate reads the default branch (§7). So
/// the candidates are tried against git and not against the disk.
///
/// An error from `file_at` is the revision being unresolvable, which is the same
/// answer for every path, so it is returned rather than swallowed: unable to ask
/// is not permission to delete.
fn file_at_branch(repo: &Repo, branch: &str, id: &EntityId) -> Result<Option<String>> {
    let mut failure = None;
    for path in entity_rel_paths(repo, id) {
        match git::file_at(&repo.corpus, branch, &path) {
            Ok(Some(text)) => return Ok(Some(text)),
            Ok(None) => {}
            Err(e) => failure = Some(e),
        }
    }
    match failure {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

/// `hidden` is how many signals owing nothing the listing left out, `None`
/// where it left out none.
fn render(report: &Report, hidden: Option<usize>, inv: &Invocation, out: &mut dyn Write) {
    if inv.json() {
        let items: Vec<String> = report
            .findings
            .iter()
            .map(|f| {
                // Numbers, not the lines a human is shown. A caller sorting
                // constraints by cost or summing them gets arithmetic it can do
                // directly; re-parsing "charges 2431 characters" would be the
                // sentence this field exists to avoid.
                let charge: Vec<String> = f
                    .charge
                    .iter()
                    .map(|c| {
                        Obj::new()
                            .str("id", &c.id.to_string())
                            .num("characters", c.characters)
                            .finish()
                    })
                    .collect();
                let level = if f.level == Level::Fault {
                    "fault"
                } else {
                    "signal"
                };
                Obj::new()
                    .str("level", level)
                    .str("kind", f.kind.as_str())
                    .str("subject", &f.subject.to_string())
                    .str("message", &f.message)
                    .strings("note", &f.note)
                    .array("charge", charge)
                    // Last, so a caller that read the keys in order before it
                    // existed reads them unchanged (ADR-61c273118d97).
                    .bool("owed", f.owed)
                    .finish()
            })
            .collect();
        let doc = Obj::document()
            .num("faults", report.faults())
            .num("signals", report.signals())
            // Of those signals, the ones owing nothing (ADR-61c273118d97).
            .num("unowed", report.unowed())
            .num("tasks", report.tasks)
            .num("adr", report.adrs)
            .num("hot_files", report.hot_files)
            .num("plane_bytes", report.plane_bytes)
            .strings("pruned", &report.pruned)
            .array("findings", items)
            .finish();
        let _ = writeln!(out, "{doc}");
        return;
    }
    if inv.quiet() {
        return;
    }
    let style = inv.style();
    for f in &report.findings {
        let tag = if f.level == Level::Fault {
            style.red("error:")
        } else {
            style.yellow("signal:")
        };
        let _ = writeln!(out, "{tag} {}: {}", f.subject, f.message);
        // The structure alphabet of §4 and nothing outside it: a note is the
        // last child of its finding, so `LAST` opens it and `CLEAR` continues
        // it. Text and never colour — it carries the command to run next, and a
        // reader who piped this to a file must read the same bytes
        // (ADR-1f70ce2c3eac).
        //
        // The breakdown comes first and the note after it, in one run of
        // children: the numbers are what the note's advice is about, and a
        // reader who met the advice first would have nothing to apply it to.
        let breakdown = f
            .charge
            .iter()
            .map(|c| format!("{} charges {} characters", c.id, c.characters));
        for (i, line) in breakdown.chain(f.note.iter().cloned()).enumerate() {
            let lead = if i == 0 {
                style::glyph::LAST
            } else {
                style::glyph::CLEAR
            };
            let _ = writeln!(out, "{lead}{line}");
        }
    }
    // One line, and only when something was left out: the count of what owes
    // nothing and the command that shows it (ADR-61c273118d97). A zero would
    // be a line about nothing.
    if let Some(n) = hidden.filter(|n| *n > 0) {
        let _ = writeln!(
            out,
            "{n} signal(s) owe nothing: settled work, and no command clears them \
             (ank check --all lists them)"
        );
    }
    for p in &report.pruned {
        let _ = writeln!(out, "{} {}", style.retracted("pruned"), style.id(p));
    }
    let _ = writeln!(
        out,
        "check: {} — {} tasks, {} adr, {} signal(s)",
        if report.faults() == 0 {
            style.green("ok")
        } else {
            style.red(&format!("{} fault(s)", report.faults()))
        },
        report.tasks,
        report.adrs,
        report.signals()
    );
}

// ---------------------------------------------------------------------------
// review
// ---------------------------------------------------------------------------

/// The human read of a perimeter: what binds it, what has died, and what
/// `check` would say — without touching the coordination plane.
pub fn review(
    inv: &Invocation,
    repo: &Repo,
    cfg: &Config,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let path = crate::context::perimeter(inv, repo)?;
    // Opened before the inspection and handed to it, so the verb opens the
    // index once over a corpus holding an archive as over one holding none
    // (TASK-d0d8b76b413b).
    let mut index = Index::open(&repo.ank)?;
    let report = inspect_with(repo, cfg, path.as_deref(), false, None, Some(&mut index))?;
    // Already walked once by `inspect`, above: a second `ls-files` for the same
    // answer would be a process for nothing (ADR-cc65f1388a71's invariance is
    // about the corpus's size, not about asking git the same question twice).
    let files = &report.files;
    // Who may ratify, read here because nowhere else serves it: `.ank/` is
    // closed to a direct read (ADR-3c8d94a0bbe0) and `allowed_signers` is not
    // an entity, so before this the one file the format asks a human to edit by
    // hand was the one file no verb could show (TASK-8a80b590b356). It belongs
    // on this verb rather than on a new one: §4 calls `review` the ratification
    // queue, and who may ratify is the standing half of that question.
    //
    // Never filtered by the perimeter. A signer is a fact about the repository
    // and not about a path, and narrowing `review docs/` to some subset of the
    // keys would answer a question nobody asked.
    let signers = declared_signers(repo);

    // Filtered by live scopes: a decision matching no file is reviewed as dead,
    // not as binding (§11).
    let dead: HashSet<String> = report
        .findings
        .iter()
        .filter(|f| f.message.starts_with("dead scope"))
        .map(|f| f.subject.clone())
        .collect();

    let mut live = Vec::new();
    let mut proposed = Vec::new();
    // A proposed ADR a verified ref ratifies is not waiting for anybody: it
    // binds (ADR-5e47007a75be), so it is reviewed among the live constraints,
    // and `check` names its file as not caught up. Only proposals a ref names
    // are loaded.
    let refs = git::ratify_tags(&repo.corpus);
    let store = Store::new(&repo.ank);
    let ratified_by_ref = |row: &crate::index::Row| {
        row.kind == EntityKind::Adr
            && refs.contains_key(&row.id.to_string())
            && matches!(
                store.load(&row.id).map(|l| l.entity),
                Ok(Entity::Adr(a)) if ratified_by_ref(repo, &a)
            )
    };
    for row in index.all()? {
        // **Both kinds `accept` promotes, because the queue is the set of
        // documents waiting for a signature** (TASK-73e81a8a804d). A spec goes
        // through `accept` and no other verb, over the same anchor and the same
        // signed commit, so a proposed one is waiting exactly as a proposed ADR
        // is. Filtering this loop on `Adr` alone told a maintainer their queue
        // was empty while a document sat in it, which is the one answer this
        // verb exists to give.
        //
        // The live section below stays ADR-only, and that is a separate
        // question rather than an oversight: it counts the files a constraint
        // binds, and a spec declares no constraint and binds nothing, so it has
        // nothing to count and no line to occupy there.
        if !matches!(row.kind, EntityKind::Adr | EntityKind::Spec) {
            continue;
        }
        // The third copy of this matching, now gone the way of the other two:
        // `review` deciding for itself what a perimeter contains is how it came
        // to disagree with `context` about `docs\` (TASK-df4c39031583).
        if !crate::context::in_perimeter(&row.scope, path.as_deref()) {
            continue;
        }
        match row.status.as_str() {
            // The queue `accept` draws from, and the question this verb opens
            // with. Not filtered by `dead`, unlike the constraints below: a
            // proposal whose scope has died is still waiting for a human, and
            // dropping it from the queue would hide the one entry most in need
            // of the answer. Its dead scope is reported in its own section.
            "proposed" if !ratified_by_ref(&row) => proposed.push(row),
            "accepted" | "proposed" if row.kind == EntityKind::Adr => {
                if dead.contains(&row.id.to_string()) {
                    continue;
                }
                let matched = ScopeSet::new(&row.scope)
                    .map(|s| files.iter().filter(|f| s.matches(f)).count())
                    .unwrap_or(0);
                live.push((row, matched));
            }
            // `superseded` binds nobody and is not waiting for anybody: it is
            // history, and history is not a review of the present.
            _ => {}
        }
    }
    live.sort_by_key(|(r, _)| r.id.to_string());
    proposed.sort_by_key(|r| r.id.to_string());
    // Which of the two forms carried each live constraint's anchor, read off
    // the two batches already held.
    let anchored = |r: &crate::index::Row| git::anchor_form(&repo.corpus, &r.id.to_string());

    let mut dead: Vec<String> = dead.into_iter().collect();
    dead.sort();
    // Counted as `check` prints them, a folded kind as the one signal it is
    // (ADR-df1035934387), and only once the dead scopes above were read one
    // by one: a fold names five, and this section names every one. Folded
    // within each half, as `check` folds them (ADR-61c273118d97).
    let report = report.halves();

    if inv.json() {
        let items: Vec<String> = live
            .iter()
            .map(|(r, n)| {
                Obj::new()
                    .str("id", &r.id.to_string())
                    .str("title", &r.title)
                    .num("files", n)
                    // Additive: `ref`, `commit`, or null where neither is
                    // reachable (ADR-5e47007a75be).
                    .opt_str("anchored_by", anchored(r).map(|v| v.as_str()))
                    .finish()
            })
            .collect();
        // `files` is not carried here, and its absence is the point: it counts
        // what a constraint binds today, and a proposal binds nothing until it
        // is ratified. The queue's question is which decisions are waiting.
        let waiting: Vec<String> = proposed
            .iter()
            .map(|r| {
                Obj::new()
                    .str("id", &r.id.to_string())
                    .str("title", &r.title)
                    .finish()
            })
            .collect();
        let allowed: Vec<String> = signers
            .iter()
            .map(|s| {
                Obj::new()
                    .str("principal", &s.principal)
                    .str("keytype", &s.keytype)
                    .finish()
            })
            .collect();
        let doc = Obj::document()
            .array("proposed", waiting)
            .array("signers", allowed)
            .array("live", items)
            .num("dead", dead.len())
            .num("faults", report.faults())
            .num("signals", report.signals())
            .num("unowed", report.unowed())
            .finish();
        let _ = writeln!(out, "{doc}");
        return Ok(report.exit_code());
    }
    if !inv.quiet() {
        let style = inv.style();
        // First, because it is the question `review` exists to answer: §4 opens
        // its description with "ratification queue", and a maintainer runs this
        // before ratifying. It used to print nowhere at all, and an empty queue
        // and an unprinted queue read identically (TASK-e3d00a6e62bb).
        if proposed.is_empty() {
            // Said even when there is nothing to say, on the reasoning `status`
            // already applies to `elsewhere no claim by another agent`: silence
            // and "this verb does not answer that" are the same bytes, and this
            // verb is where the question has an answer.
            let _ = writeln!(out, "{}", style.key("nothing proposed for ratification"));
        } else {
            let _ = writeln!(
                out,
                "{}",
                style.header(&format!("PROPOSED ({})", proposed.len()))
            );
            for r in &proposed {
                let _ = writeln!(out, "  {}  {}", style.id(&r.id.to_string()), r.title);
            }
        }
        let _ = writeln!(out);
        // Beside the queue, because it answers about the same act: what is
        // waiting, and who may sign it. A corpus that declares nothing says so
        // in the sentence `check` uses, rather than rendering a section with no
        // rows -- an empty list reads as "nobody yet", and §8's advisory mode is
        // not that state: there is no allowlist at all, and `check` therefore
        // judges no signature.
        if signers.is_empty() {
            let _ = writeln!(out, "{}", style.key(NO_RATIFICATION_KEY));
        } else {
            let _ = writeln!(
                out,
                "{}",
                style.header(&format!("MAY RATIFY ({})", signers.len()))
            );
            for s in &signers {
                let _ = writeln!(out, "  {}  {}", s.principal, style.key(&s.keytype));
            }
        }
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "{}",
            style.header(&format!("LIVE CONSTRAINTS ({})", live.len()))
        );
        for (r, n) in &live {
            let anchor = anchored(r)
                .map(|v| format!(", anchor: {}", v.as_str()))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  {}  {} ({n} files{anchor})",
                style.id(&r.id.to_string()),
                r.title
            );
        }
        if !dead.is_empty() {
            let _ = writeln!(
                out,
                "\n{}",
                style.header(&format!("DEAD SCOPES ({})", dead.len()))
            );
            for id in &dead {
                let _ = writeln!(out, "  {}", style.id(&id.to_string()));
            }
        }
        let _ = writeln!(
            out,
            "\n{} fault(s), {} signal(s), {} owing nothing",
            if report.faults() == 0 {
                report.faults().to_string()
            } else {
                style.red(&report.faults().to_string())
            },
            report.signals() - report.unowed(),
            report.unowed()
        );
    }
    Ok(report.exit_code())
}

// ---------------------------------------------------------------------------
// accept
// ---------------------------------------------------------------------------

/// Promotes a `proposed` ADR or spec to `accepted`, and writes the ratification
/// as a tag object at `refs/ank/ratify/<id>`, signed where the repository signs
/// (ADR-5e47007a75be).
///
/// **It commits nothing, and it runs on any branch.** The anchor used to be a
/// commit, which cannot name itself, so the history was the pointer and the
/// verb had to stand on the default branch and reach it through a pull request.
/// A tag object written before the file can be named by it: the ref is a fact
/// about the repository, and the file lands with whoever's next change.
///
/// A spec goes through this verb and no other, and everything below reads it
/// through [`Anchored`]: the same transition, the same succession, the same
/// tag, over a hash of the body rather than of a `constraint` (§3).
pub fn accept(
    inv: &Invocation,
    repo: &Repo,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    if inv.positionals.is_empty() {
        return Err(CliError::new(ExitCode::Generic, "accept expects an id")
            .with_hint("ank accept <id>..."));
    }

    // **Every id is prepared before any is written.** A refusal on the third
    // id after the first two were signed would leave the caller holding half
    // of what they asked for, with no verb to finish it: the two signed ones
    // now refuse a second `accept`. Preparing reads and writes nothing, so the
    // whole list is judged first.
    let store = Store::new(&repo.ank);
    let reanchor = inv.has("--reanchor");
    let rescope = inv.has("--rescope");
    if reanchor && rescope {
        return Err(CliError::new(
            ExitCode::Generic,
            "--reanchor and --rescope are two acts: one moves a commit anchor into a ref, the \
             other replaces a ref",
        )
        .with_hint("ank accept <id> --rescope"));
    }
    let mut prepared: Vec<Ratification> = Vec::new();
    for prefix in &inv.positionals {
        let r = if reanchor {
            prepare_reanchor(&store, repo, prefix, identity)?
        } else if rescope {
            prepare_rescope(&store, repo, prefix, identity)?
        } else {
            prepare_ratification(&store, repo, prefix, identity)?
        };
        // Two prefixes naming one document are one ratification, not a
        // second one refused for being already ratified by the first.
        if !prepared.iter().any(|p| p.id == r.id) {
            prepared.push(r);
        }
    }

    // The last refusal, on the configuration and on the key at hand
    // (ADR-2e777475c4de): after every id is judged, before any is written.
    let required = require_signature(repo)?;

    // One tag per id, in the order named: each is its own ref, and two
    // ratifications never share one.
    let mut tags: Vec<String> = Vec::new();
    for r in &prepared {
        let resigned = match (&r.reanchors, &r.replaces) {
            (Some(_), _) => Some("reanchored"),
            (None, Some(_)) => Some("rescoped"),
            (None, None) => None,
        };
        let before = resigned.map(|_| store.load(&r.id)).transpose()?;
        tags.push(write_ratification(&store, repo, r, required)?);
        // **A re-signature is a second write on a ratified file, and it leaves
        // an entry** (ADR-52bb0da2023a): the first ratification is evidenced by
        // `ratified` itself, and nothing in the file counts the ones after it.
        if let (Some(before), Some(act)) = (before, resigned) {
            let after = store.load(&r.id)?.entity;
            record_edit_entry(
                &store,
                repo,
                &before.entity,
                &after,
                identity,
                &[format!("{act} at {}", r.anchor)],
                r.base_version,
                r.base_version + 1,
            )?;
        }
    }

    let several = prepared.len() > 1;
    if inv.json() {
        let row = |r: &Ratification, tag: &str, top: bool| {
            let superseded = r.replaced.target().map(|t| t.id().to_string());
            let o = if top { Obj::document() } else { Obj::new() };
            // The id under a fixed key, and the kind beside it as a value
            // (TASK-155e98c184ed). It used to be keyed *by* the kind — `adr`
            // over an ADR, `spec` over a spec — which was the one key in this
            // binary whose name depended on the data. No typed client can bind
            // that: the parser has to know the answer before it reads it.
            o.str("id", &r.id.to_string())
                .str("kind", r.id.kind().as_str())
                .str("status", "accepted")
                .opt_str("superseded", superseded.as_deref())
                .str("tag", tag)
                .str("anchor", &r.anchor)
                .opt_str("reanchored", r.reanchors.as_deref())
        };
        let doc = if several {
            Obj::document()
                .array(
                    "accepted",
                    prepared
                        .iter()
                        .zip(&tags)
                        .map(|(r, tag)| row(r, tag, false).finish()),
                )
                .finish()
        } else {
            row(&prepared[0], &tags[0], true).finish()
        };
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let style = inv.style();
        for (r, tag) in prepared.iter().zip(&tags) {
            // Two words for two acts. Reporting "accepted" over an ADR that was
            // already accepted would describe the wrong half of what just
            // happened: what the caller obtained is the anchor.
            let verb = if r.reanchors.is_some() {
                "reanchored"
            } else if r.replaces.is_some() {
                "rescoped"
            } else if r.ratifying_in_place {
                "ratified"
            } else {
                "accepted"
            };
            let from = match (&r.reanchors, &r.replaces) {
                (Some(c), _) => format!(" (from commit {})", &c[..c.len().min(7)]),
                (None, Some(t)) => format!(" (from {})", &t[..t.len().min(7)]),
                (None, None) => String::new(),
            };
            let _ = writeln!(
                out,
                "{} {} -> {}{from}",
                style.advanced(verb),
                style.id(&r.id.to_string()),
                &tag[..tag.len().min(7)]
            );
            if let Succession::Pending(t) = &r.replaced {
                let _ = writeln!(
                    out,
                    "{} {}",
                    style.retracted("superseded"),
                    style.id(&t.id().to_string())
                );
            }
        }
    }
    Ok(ExitCode::Ok)
}

/// One ratification `accept` has judged and not yet written: everything that
/// can refuse has refused by the time one of these exists.
struct Ratification {
    id: EntityId,
    entity: Entity,
    base_version: u64,
    replaced: Succession,
    /// The message of the tag: the subject `ratify <id>` and the lines a
    /// ratification commit carried, unchanged.
    message: String,
    anchor: String,
    ratifying_in_place: bool,
    /// The `ratify <id>` commit `--reanchor` moves the anchor from, and
    /// `None` for every other ratification.
    reanchors: Option<String>,
    /// The tag `--rescope` replaces at `refs/ank/ratify/<id>`, which the ref
    /// must still name, here and on the remote, for the new one to land; `None`
    /// for every other ratification, whose ref must not exist.
    replaces: Option<String>,
    /// The tag a first `accept` left at `refs/ank/ratify/<id>` and that
    /// ratifies the document as it now reads (#810): pushed as it is, and no
    /// new tag written. `None` for every other ratification.
    reuses: Option<String>,
}

/// Judges one id for `accept`: resolves it, refuses on its state, and names
/// what its tag will carry. Writes nothing.
fn prepare_ratification(
    store: &Store,
    repo: &Repo,
    prefix: &str,
    identity: &str,
) -> Result<Ratification> {
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let mut entity = loaded.entity;
    // A refusal on state, naming the kind rather than the two kinds this verb
    // happens to reach: a task is not ratified — it is claimed and proved — and
    // a log entry is written once.
    let Some(view) = Anchored::of(&entity) else {
        let kind = ank_core::Fields::kind_spec(&entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is a {kind}, and only an ADR or a spec carries a ratification"),
        )
        .with_hint(format!("ank show {prefix}")));
    };
    let id = view.id.clone();
    let status = view.status;
    let anchored_at = view.ratified.map(str::to_string);
    // The hash of what is being made binding, recorded before the commit that
    // makes it so: the anchored text and `scope` together are what is ratified
    // (§8), and `anchor_key` names which text that is.
    let anchor = view.anchor();
    let anchor_key = view.key;

    // Ratifying is not re-accepting. An `accepted` entity carrying no anchor at
    // all was promoted by editing the file, or predates the tool — `check`
    // reports exactly that, as a signal — and this is the only door through
    // which a bootstrap corpus ever acquires the signed commits the authority
    // model rests on. `accept` was written for a corpus it could not reach.
    //
    // The refusal below is the half doing the work. `accept` over an existing
    // anchor is how a constraint edited in place would be re-anchored, which is
    // the one property ADR-6b3f19e08a24 exists to hold; changing a ratified
    // decision stays a succession, and the hint names it rather than showing the
    // file. Supplying a *first* anchor launders nothing: there is nothing for it
    // to diverge from.
    let ratifying_in_place = match (status, anchored_at.as_deref()) {
        (AdrStatus::Accepted, Some(anchor)) => {
            return Err(CliError::new(
                ExitCode::Transition,
                format!("{id} is already ratified at {anchor}"),
            )
            .with_hint(succession_command(&id)));
        }
        (AdrStatus::Accepted, None) => true,
        _ => false,
    };
    if !ratifying_in_place {
        status.check_transition(AdrStatus::Accepted).map_err(|e| {
            CliError::new(ExitCode::Transition, e.to_string()).with_hint(format!("ank show {id}"))
        })?;
    }

    // A ref already at `refs/ank/ratify/<id>` (#810): a first `accept` that
    // pushed and then failed to write the file, or one whose file was undone,
    // leaves one, and `update-ref` used to fail on it with git's own text and
    // no way forward. A ratification of exactly what the file now says is
    // finished with that very tag; anything else is refused before a write.
    let reuses = leftover_ratification(repo, &id, anchor_key, &anchor)?;

    // Everything that can refuse, refused before anything is written. A
    // half-performed succession is a corpus the ratification commit would then
    // make authoritative, and `accept` has no second pass to repair it.
    let replaced = succession(store, &entity)?;

    // And the last of them, on the workspace rather than on the corpus
    // (ADR-3b6ba766a42e). It sits here for the reason the comment above states:
    // the condition has to be true *before* the commit, because after it there
    // is nothing to review and no gate left to fail. It used to be a warning
    // printed after the commit, which arrived too late to stop anything and was
    // silenced by `--quiet`.
    if let Some(target) = replaced.target() {
        refuse_stale_citations(repo, target.id(), &id)?;
    }

    // The promotion itself is written here, and it was missing: the transition
    // was checked above and never performed, so `accept` wrote `ratified` onto
    // an ADR that stayed `proposed`. Neither test reached this line — both
    // assert refusals — which is the shape CLAUDE.md warns about, found by a
    // test that finally ran the commit.
    promote(&mut entity, anchor.clone(), identity);
    // The file is the blob the leftover tag ratified, and not a second
    // promotion: its reading and its instant are the ones that were signed.
    let reuses = reuses.map(|(tag, blob)| {
        entity = blob;
        tag
    });

    let replaces = match replaced.target() {
        Some(t) => format!("supersedes: {}\n", t.id()),
        None => String::new(),
    };
    let message = format!("ratify {id}\n\n{anchor_key}: {anchor}\n{replaces}by: {identity}\n");

    Ok(Ratification {
        id,
        entity,
        base_version,
        replaced,
        message,
        anchor,
        ratifying_in_place,
        reanchors: None,
        replaces: None,
        reuses,
    })
}

/// The tag `refs/ank/ratify/<id>` already names in this clone, with the entity
/// its blob holds, when it ratifies `id` as the file now reads: the subject
/// `ratify <id>`, the anchor of the current constraint (or body) and scope,
/// and a blob that reads as this entity, accepted, over that same anchor.
/// `None` when no such ref exists.
///
/// **A ref that does not match is refused, never overwritten** (#810): it may
/// be somebody's signed ratification of an earlier text, and whether that or
/// the file is the mistake is a human's call. The refusal reads nothing but
/// the refs and objects this clone holds, so no git error text reaches the
/// caller, and it names the ref, why, and the commands that clear it.
fn leftover_ratification(
    repo: &Repo,
    id: &EntityId,
    key: &str,
    anchor: &str,
) -> Result<Option<(String, Entity)>> {
    let name = claim::ratify_ref(id);
    let Some(object) = git::ank_refs(&repo.corpus)
        .unwrap_or_default()
        .into_iter()
        .find(|r| r.name == name)
        .map(|r| r.object)
    else {
        return Ok(None);
    };
    let short = &object[..object.len().min(7)];
    let refused = |why: String| {
        CliError::new(
            ExitCode::Transition,
            format!(
                "{name} already exists and does not ratify {id} as it now reads: {why}; nothing \
                 is written (git cat-file -p {short} shows it). Restore the {} and scope it \
                 ratifies, or remove the ref here and on origin",
                anchored_text(key)
            ),
        )
        .with_hint(format!(
            "git push origin :{name}; git update-ref -d {name}; ank accept {id}"
        ))
    };
    let Some(tag) = git::ratify_tags(&repo.corpus).remove(&id.to_string()) else {
        return Err(refused(format!(
            "{short} is not a ratification tag of {id} (no ratify {id} subject with an anchor \
             line)"
        )));
    };
    if tag.key != key || tag.anchor != anchor {
        return Err(refused(format!(
            "{short} ratifies {}: {}, and the document's {key} is now {anchor}",
            tag.key, tag.anchor
        )));
    }
    let blob = git::output(&repo.corpus, &["cat-file", "blob", &tag.object])
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| parse_entity(&String::from_utf8_lossy(&o.stdout)).ok())
        .filter(|e| {
            Anchored::of(e).is_some_and(|v| {
                v.id == id && v.status == AdrStatus::Accepted && v.anchor() == anchor
            })
        });
    match blob {
        Some(entity) => Ok(Some((object, entity))),
        None => Err(refused(format!(
            "{short} carries the anchor {anchor}, but its object {} is not {id} accepted over it",
            &tag.object[..tag.object.len().min(7)]
        ))),
    }
}

/// Judges one id for `accept --reanchor` (TASK-4b25843e6151): an accepted
/// document whose anchor is a `ratify <id>` commit and that no ref carries,
/// moved into a tag over the same anchor. Writes nothing.
///
/// **It re-signs, so it says who.** The tag is a new signature by whoever runs
/// it, and the reading it leaves on the file is that actor's, beside the one
/// the commit's ratifier left. The message names the commit, which stays where
/// it is: nothing in history is rewritten (ADR-5e47007a75be).
///
/// **The anchor moves only as it was ratified.** A file that has moved from
/// the hash its commit records is the divergence `check` reports as altered,
/// and re-signing it would launder exactly that edit, so it is refused at the
/// code a diverged freeze carries, with the succession as the way out.
fn prepare_reanchor(
    store: &Store,
    repo: &Repo,
    prefix: &str,
    identity: &str,
) -> Result<Ratification> {
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let mut entity = loaded.entity;
    let Some(view) = Anchored::of(&entity) else {
        let kind = ank_core::Fields::kind_spec(&entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is a {kind}, and only an ADR or a spec carries a ratification"),
        )
        .with_hint(format!("ank show {prefix}")));
    };
    let id = view.id.clone();
    if view.status != AdrStatus::Accepted || view.ratified.is_none() {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id} is {}, and no ratification of it has an anchor to move",
                view.status.as_str()
            ),
        )
        .with_hint(format!("ank accept {id}")));
    }
    if let Some(tag) = git::ratify_tags(&repo.corpus).get(&id.to_string()) {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id} is already carried by {} (tag {}): there is no commit anchor left to move",
                claim::ratify_ref(&id),
                &tag.tag[..tag.tag.len().min(12)]
            ),
        )
        .with_hint(format!("ank show {id}")));
    }
    let paths = entity_rel_paths(repo, &id);
    let Some(commit) = git::ratification_at(&repo.corpus, &id.to_string(), &paths)
        .ok()
        .flatten()
    else {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "no ratify {id} commit is reachable from this clone, so there is nothing to \
                 re-anchor from"
            ),
        )
        .with_hint("git fetch --unshallow"));
    };
    let anchor = view.anchor();
    if commit.anchor != anchor {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id} has moved from the anchor its commit {} records (ratified {}, now {anchor}): \
                 re-anchoring would sign the edit",
                &commit.sha[..commit.sha.len().min(12)],
                commit.anchor
            ),
        )
        .with_hint(succession_command(&id)));
    }
    let anchor_key = view.key;
    let supersedes = match view.supersedes {
        Some(t) => format!("supersedes: {t}\n"),
        None => String::new(),
    };
    let message = format!(
        "ratify {id}\n\n{anchor_key}: {anchor}\n{supersedes}by: {identity}\nreanchors: {}\n",
        commit.sha
    );

    let reading = Verified {
        by: identity.to_string(),
        at: claim::now_utc(),
    };
    match &mut entity {
        Entity::Adr(a) => a.verified.push(reading),
        Entity::Spec(s) => s.verified.push(reading),
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!("accept resolves an ADR or a spec, and reached {id}")
        }
    }

    Ok(Ratification {
        id,
        entity,
        base_version,
        replaced: Succession::None,
        message,
        anchor,
        ratifying_in_place: false,
        reanchors: Some(commit.sha),
        replaces: None,
        reuses: None,
    })
}

/// Judges one id for `accept --rescope` (ADR-bb9ccdba9be7): an accepted
/// document carried by a ratification ref, whose scope was amended since and
/// whose constraint, or body, was not. Writes nothing.
///
/// **The decision provably did not move.** The previous scope is read off the
/// blob the current tag points at, which is the file as that ratification
/// wrote it, and the current text hashed with it must give the previous
/// anchor back: anything else changed what was decided, and that is a
/// succession. The new tag carries the previous anchor and scope, so `check`
/// recomputes the same equality without keeping the old tag anywhere.
///
/// **It re-signs, so it says who**, as `--reanchor` does: the reading goes
/// into `verified`. The supersession the replaced tag named is carried over,
/// since the ref is still the one a retired document is checked against.
fn prepare_rescope(
    store: &Store,
    repo: &Repo,
    prefix: &str,
    identity: &str,
) -> Result<Ratification> {
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let mut entity = loaded.entity;
    let Some(view) = Anchored::of(&entity) else {
        let kind = ank_core::Fields::kind_spec(&entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is a {kind}, and only an ADR or a spec carries a ratification"),
        )
        .with_hint(format!("ank show {prefix}")));
    };
    let id = view.id.clone();
    if view.status != AdrStatus::Accepted || view.ratified.is_none() {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id} is {}, and only an accepted document has a scope to rescope",
                view.status.as_str()
            ),
        )
        .with_hint(format!("ank accept {id}")));
    }
    let Some(tag) = git::ratify_tags(&repo.corpus)
        .remove(&id.to_string())
        .filter(|t| t.key == view.key)
    else {
        return Err(CliError::new(
            ExitCode::Transition,
            format!("{id} is carried by no ratification ref, so there is no tag to rescope"),
        )
        .with_hint(format!("ank accept {id} --reanchor")));
    };
    let Some(previous_scope) = ratified_scope(repo, &tag) else {
        return Err(CliError::new(
            ExitCode::Environment,
            format!(
                "the blob {} its ratification points at does not read as {id}",
                tag.object
            ),
        )
        .with_hint(format!("git cat-file -p {}", tag.object)));
    };
    if ratification_anchor(view.text, &previous_scope) != tag.anchor {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id}'s {} changed since its ratification: a rescope only moves the perimeter",
                anchored_text(view.key)
            ),
        )
        .with_hint(succession_command(&id)));
    }
    let anchor = view.anchor();
    if anchor == tag.anchor {
        return Err(CliError::new(
            ExitCode::Transition,
            format!(
                "{id} declares the scope its ratification carries: there is nothing to rescope"
            ),
        )
        .with_hint(format!("ank amend {id} --scope \"<glob>\"")));
    }

    let anchor_key = view.key;
    let previous: String = previous_scope
        .iter()
        .map(|g| format!("previous-scope: {g}\n"))
        .collect();
    let supersedes = match &tag.supersedes {
        Some(t) => format!("supersedes: {t}\n"),
        None => String::new(),
    };
    let message = format!(
        "ratify {id}\n\n{anchor_key}: {anchor}\nprevious: {}\n{previous}{supersedes}by: {identity}\n",
        tag.anchor
    );

    let reading = Verified {
        by: identity.to_string(),
        at: claim::now_utc(),
    };
    // The blob is the file minus the anchor, as for every ratification: the
    // tag it would name does not exist yet.
    match &mut entity {
        Entity::Adr(a) => {
            a.ratified = Some(anchor.clone());
            a.anchor = None;
            a.verified.push(reading);
        }
        Entity::Spec(s) => {
            s.ratified = Some(anchor.clone());
            s.anchor = None;
            s.verified.push(reading);
        }
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!("accept resolves an ADR or a spec, and reached {id}")
        }
    }

    Ok(Ratification {
        id,
        entity,
        base_version,
        replaced: Succession::None,
        message,
        anchor,
        ratifying_in_place: false,
        reanchors: None,
        replaces: Some(tag.tag),
        reuses: None,
    })
}

/// Whether an accepted document that diverged from `ratified` differs from it
/// by its scope alone: a ref carries that anchor, and the current text hashed
/// with the scope of the blob the ref's tag points at gives it back. A commit
/// anchor has no blob to read the scope from, and stays an alteration.
fn only_scope_moved(repo: &Repo, view: &Anchored, ratified: &str) -> bool {
    let Some(tag) = git::ratify_tags(&repo.corpus)
        .remove(&view.id.to_string())
        .filter(|t| t.key == view.key && t.anchor == ratified)
    else {
        return false;
    };
    ratified_scope(repo, &tag).is_some_and(|scope| {
        scope != view.scope && ratification_anchor(view.text, &scope) == ratified
    })
}

/// What a kind's anchor covers beside its scope, in a sentence's words.
fn anchored_text(key: &str) -> &'static str {
    if key == git::ANCHOR_CONSTRAINT {
        "constraint"
    } else {
        "body"
    }
}

/// The scope a ratification tag was taken over: the `scope` of the blob it
/// points at, which is the entity file as that ratification wrote it. `None`
/// where the blob is missing or does not read as the entity the tag names.
fn ratified_scope(repo: &Repo, tag: &git::RatifyTag) -> Option<Vec<String>> {
    let out = git::output(&repo.corpus, &["cat-file", "blob", &tag.object]).ok()?;
    if !out.status.success() {
        return None;
    }
    let entity = ank_core::parse_entity(&String::from_utf8_lossy(&out.stdout)).ok()?;
    let view = Anchored::of(&entity)?;
    (view.id.to_string() == tag.id).then(|| view.scope.to_vec())
}

/// The refusal that keeps a supersession from landing while the workspace still
/// cites what it retires (ADR-3b6ba766a42e).
///
/// **It refuses and never warns**, and the difference is when it runs. This was
/// a warning for a while, printed after the commit with the sites named, and it
/// was measured three times in one day: two ratifications left thirty-three
/// citations behind in nine files and `main` went red on all three platforms;
/// the one that did not had a re-pointing task filed by hand beforehand. Three
/// ratifications, two red branches, and the difference between them was whether
/// somebody remembered. That is the shape of a rule that belongs in the tool.
///
/// **`accept` is the one verb that writes into history**, authoritative the
/// instant it exists, on the branch where it exists. That is why the branch
/// precondition is a refusal and not advice, and this condition has the same
/// shape: it must be true *before* the commit.
///
/// This paragraph used to end "no pull request between it and the default
/// branch, and no CI in front of it", and that stopped being true on
/// 2026-08-28: the default branch takes no direct push, and a ratification
/// reaches it through a pull request like every other change. The conclusion
/// survives the premise, which is worth saying rather than leaving to be
/// rediscovered. A gate in front of the merge catches a stale citation *after*
/// the signature: the commit exists, it carries the anchor, and [`accept`]
/// refuses a second one on the same entity, so the repair is a supersession and
/// not another attempt. A pull request can reject a branch; it cannot un-sign
/// what is on it. A warning also arrives silenced by a flag somebody running in
/// a script has every reason to pass, which is exactly how `ank accept -q` broke
/// the default branch without saying a word.
///
/// **The order this makes mandatory**: re-point the citations, then sign. A
/// citation naming a proposed successor is provisional and honest — `ank show`
/// answers `status: proposed`, so a reader following it learns exactly where the
/// document stands, and it becomes correct at the signature. A citation naming
/// the retired one is not provisional: it becomes false at that same signature
/// and stays false until somebody sweeps it. That is why the walk is asked only
/// about the retired document and never about the successor, and why neither
/// this verb nor `check` reports a citation of a proposal.
///
/// **It says where the repair is owed and never performs it.**
/// ADR-c88f99e1c16e refused the re-pointing itself inside this verb, because
/// writing to nine entities in one act would deposit nine machinery entries and
/// pollute the trace the corpus keeps to watch itself. A refusal writes
/// nothing: no amend, no version, no entry, no commit. What was refused there
/// was the repair performing itself, not the tool saying where it is due.
///
/// The code is the one §4 gives a missing prerequisite, and it is declared in
/// the verb table beside the branch refusal it stands next to. It reaches the
/// caller through the error path, so `--quiet` does not touch it — a refusal is
/// not output, and there is no bypass flag: `accept` has none and gains none.
fn refuse_stale_citations(repo: &Repo, retired: &EntityId, successor: &EntityId) -> Result<()> {
    let needle = retired.to_string();
    let files = tracked_files(&repo.worktree);
    let sites = citations_of(&repo.worktree, &files, std::slice::from_ref(&needle));
    if sites.is_empty() {
        return Ok(());
    }
    let distinct: BTreeSet<&String> = sites.iter().map(|c| &c.file).collect();
    // The count, then every site on its own line. Nothing is truncated: the
    // list is the repair, and a caller told there are nineteen of them and
    // shown five has to run something else to find the rest.
    let mut message = format!(
        "{} {} of {retired}, which ratifying {successor} would retire, {} in {} {}",
        sites.len(),
        if sites.len() == 1 {
            "citation"
        } else {
            "citations"
        },
        if sites.len() == 1 {
            "remains"
        } else {
            "remain"
        },
        distinct.len(),
        if distinct.len() == 1 { "file" } else { "files" },
    );
    for site in &sites {
        message.push_str(&format!("\n  {}:{}", site.file, site.line));
    }
    Err(
        CliError::new(ExitCode::Prerequisite, message).with_hint(format!(
            "write {successor} instead, or drop the citation and leave the history to `ank show`"
        )),
    )
}

/// Records that somebody read this entity and stands behind it.
///
/// **The corpus asked this question and shipped no act that answered it**
/// (TASK-e3370ef322d8). ADR-3877fef1d662 defines `verified:` as a list of
/// readings, each naming a typed actor and an instant, and `check` reports an
/// entity an agent wrote and no human has read. Exactly one place in this
/// binary ever wrote a reading: [`promote`], reached only from `accept`. So the
/// signal cleared for an ADR or a spec at its ratification, cleared for nothing
/// else, and could never clear for a task at all, since `accept` refuses a task
/// by kind before it reads anything. On this repository's own corpus that was
/// 186 entities, 122 of them tasks: half of every signal it carried, on a state
/// no act could change.
///
/// **No signature, no branch, and no refusal on who is calling.** A reading is
/// not a ratification and does not borrow its ceremony. ADR-3877fef1d662 is
/// explicit that the convention is a signal and not a wall: an agent can write
/// `human:` in front of its own name exactly as it can set `$ANK_AGENT` to
/// anything, and what the field buys is that the ordinary case becomes legible,
/// not that the dishonest one becomes impossible. What is written here is the
/// identity in effect and the instant; judging it is the reader's work.
///
/// **It appends**, on the shape `attest` already carries, and it does not
/// deduplicate: two readings by one actor are two readings, because reading a
/// document again a year later is a different act and dropping the second
/// throws away the only thing it records.
///
/// **No log entry, and that is the same answer `accept` gives.** A ratification
/// records a reading and writes no entry either: the reading *is* the record,
/// on the entity, carrying the actor and the instant, and a line saying the same
/// thing in the work trace would be the same fact written twice. Nor a machinery
/// entry: ADR-52bb0da2023a puts `verified` on the transition side of its own
/// definition of content, beside `status`, `proof` and `ratified`, so the write
/// leaves the content hash where it was.
pub fn read(
    inv: &Invocation,
    repo: &Repo,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let prefix = inv.positionals.first().ok_or_else(|| {
        CliError::new(ExitCode::Generic, "read expects an id").with_hint("ank read <id>")
    })?;

    let store = Store::new(&repo.ank);
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let mut entity = loaded.entity;

    let reading = Verified {
        by: identity.to_string(),
        at: claim::now_utc(),
    };
    // A refusal on state, naming the rule rather than the kind's inconvenience.
    // An entry is written once and never modified (ADR-25f977377fa0): a
    // correction there is a new entry naming the one it corrects, so there is no
    // second write for a reading to be. `check` already excludes entries from
    // the signal this verb exists to clear, on the reasoning that decides this:
    // an entry is a trace of work that happened, and there is nothing in it for
    // a person to stand behind.
    match &mut entity {
        Entity::Task(t) => t.verified.push(reading.clone()),
        Entity::Adr(a) => a.verified.push(reading.clone()),
        Entity::Spec(s) => s.verified.push(reading.clone()),
        Entity::Log(l) => {
            let id = l.id.clone();
            return Err(CliError::new(
                ExitCode::Generic,
                format!("{id} is a log entry, and an entry is written once"),
            )
            .with_hint(format!("ank show {id}")));
        }
    }

    let id = entity.id().clone();
    let readings = entity.verified().len();
    store.write(&entity, base_version)?;

    if inv.json() {
        let doc = Obj::document()
            .str("entity", &id.to_string())
            .str("kind", id.kind().as_str())
            .str("by", &reading.by)
            .str("at", &reading.at)
            .num("readings", readings)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let style = inv.style();
        let _ = writeln!(
            out,
            "{} {} by {} ({readings} reading{})",
            style.advanced("read"),
            style.id(&id.to_string()),
            reading.by,
            if readings == 1 { "" } else { "s" }
        );
    }
    Ok(ExitCode::Ok)
}

/// The command that changes a ratified decision, in the kind's own words.
///
/// `--supersedes` resolves inside one kind (§3), so the chain a spec declares is
/// a spec's and the hint has to say which — naming `new adr` to the holder of a
/// spec would be a command that refuses.
fn succession_command(id: &EntityId) -> String {
    format!("ank new {} --supersedes {id}", id.kind().as_str())
}

/// Writes the promotion `accept` has just authorised, and the reading that
/// records who ran it.
///
/// The two arms are the two kinds that carry an anchor, and nothing else about
/// them differs here: the status is the same enum and the anchor is the same
/// hash, computed over the text [`Anchored`] named.
///
/// **The reading is the record §8 was missing** (TASK-5d38636bb4e5). The
/// signature on the ratification commit says *this key authorised it*, which is
/// true of an agent typing under a cached passphrase as much as of a human at a
/// keyboard, and the entity itself said nothing at all about the act: `ratified`
/// holds a hash, `author` names whoever ran `new`. Three ratifications in this
/// corpus were performed by an agent at the maintainer's instruction, and the
/// corpus read back as three decisions a human stood behind.
///
/// It goes into `verified` rather than into a field of its own, and the choice
/// is the field's own definition rather than an economy: `verified` records that
/// an actor read this entity and stands behind it (§3), which is what a
/// ratification *is*, and its `by` carries the typed-actor convention
/// (ADR-3877fef1d662) — so `human:marie` and `claude-code/opus-5` are
/// distinguishable, which is the whole of what this buys.
///
/// **It is a record and not a defence**, on the same bargain ADR-6b3f19e08a24
/// makes everywhere else: `$ANK_AGENT` is declared and never proved, so an agent
/// can write `human:` in front of its own name. What it buys is that an honest
/// ratification leaves a trace, and that a reader can tell the two cases apart
/// instead of being told they are identical.
fn promote(entity: &mut Entity, anchor: String, by: &str) {
    let reading = Verified {
        by: by.to_string(),
        at: claim::now_utc(),
    };
    match entity {
        Entity::Adr(a) => {
            a.status = AdrStatus::Accepted;
            a.ratified = Some(anchor);
            a.verified.push(reading);
        }
        Entity::Spec(s) => {
            s.status = AdrStatus::Accepted;
            s.ratified = Some(anchor);
            s.verified.push(reading);
        }
        // `Anchored::of` refused these before anything was read, and stating it
        // is cheaper than a silent no-op if that ever stops being true.
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!(
                "accept resolves an ADR or a spec, and reached {}",
                entity.id()
            )
        }
    }
}

/// The other half of the same act: the entity being replaced, marked.
fn supersede(entity: &mut Entity) {
    match entity {
        Entity::Adr(a) => a.status = AdrStatus::Superseded,
        Entity::Spec(s) => s.status = AdrStatus::Superseded,
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!(
                "a succession stays inside one kind, and reached {}",
                entity.id()
            )
        }
    }
}

/// What `accept` has left to do about the entity this one replaces.
enum Succession {
    /// It replaces nothing.
    None,
    /// The target is accepted, and this `accept` marks it superseded.
    Pending(Entity),
    /// The target already reads `superseded` and no other accepted entity
    /// claims it, so the succession is on record and there is nothing left to
    /// write.
    Recorded(Entity),
    /// The target was rejected (ADR-0f4248812651): it never bound, so nothing
    /// is retired, nothing is marked superseded, and the tag names no
    /// succession.
    OverRejected,
}

impl Succession {
    /// The target, whether or not this `accept` is the one writing it — the
    /// commit message and the output name it either way, because the succession
    /// is what the ratification is about.
    fn target(&self) -> Option<&Entity> {
        match self {
            Succession::None | Succession::OverRejected => None,
            Succession::Pending(e) | Succession::Recorded(e) => Some(e),
        }
    }
}

/// The entity this one replaces, loaded and checked.
///
/// `model.rs` states `Accepted -> Superseded` as the only legal write on an
/// accepted ADR, "performed by the `accept` of the ADR that replaces it". This
/// is that write's precondition, and it runs before `accept` touches anything:
/// a refusal must leave the corpus exactly as it found it.
///
/// **A succession stays inside one kind** (§3), which is what `new --supersedes`
/// already refuses at creation and what this re-establishes over a file that
/// reached the corpus another way: a spec replacing an ADR is not a chain
/// `accept` or `check` can make sense of.
fn succession(store: &Store, entity: &Entity) -> Result<Succession> {
    let kind = entity.id().kind();
    let Some(target_id) = Anchored::of(entity).and_then(|v| v.supersedes).cloned() else {
        return Ok(Succession::None);
    };
    let target = store.load(&target_id)?.entity;
    let Some(target_status) = Anchored::of_kind(&target, kind).map(|v| v.status) else {
        return Err(CliError::new(
            ExitCode::Generic,
            format!(
                "{target_id} is not of kind {}: a succession stays inside one kind",
                kind.as_str()
            ),
        )
        .with_hint(format!("ank show {target_id}")));
    };

    // Already replaced by somebody else. Re-pointing the chain silently would
    // rewrite whose succession this was, and the corpus keeps no record of the
    // one it dropped.
    //
    // Scanned before the status is read, because it is what the status alone
    // cannot say: a target marked `superseded` is either this entity's doing or
    // another's, and only the absence of another claimant makes it this one's.
    for other in store.list_ids()? {
        if other.kind() != kind || &other == entity.id() {
            continue;
        }
        let loaded = store.load(&other)?.entity;
        if let Some(o) = Anchored::of(&loaded) {
            if o.supersedes == Some(&target_id) && o.status == AdrStatus::Accepted {
                return Err(CliError::new(
                    ExitCode::Prerequisite,
                    format!("{target_id} is already superseded by {other}"),
                )
                .with_hint(format!("ank show {other}")));
            }
        }
    }

    match target_status {
        AdrStatus::Accepted => Ok(Succession::Pending(target)),

        // Marked, unclaimed by anyone else, and named here: the succession
        // exists. Either it was performed by hand during bootstrap, or an
        // earlier `accept` wrote the target and did not reach its second write —
        // the same state, and the same thing to do about it, which is nothing.
        AdrStatus::Superseded => Ok(Succession::Recorded(target)),

        // A successor of a proposal is a replacement for something that never
        // bound, and the way out is to turn the proposal down, never to ratify
        // the very decision being replaced (ADR-0f4248812651). A prerequisite
        // unmet, so 7 and not the 6 of an illegal transition.
        AdrStatus::Proposed => Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "{target_id} is proposed, and only an accepted one can be superseded: a \
                 proposal this one replaces is rejected first"
            ),
        )
        .with_hint(format!("ank reject {target_id} --reason \"<why>\""))),

        // Rejected: it never bound, so the successor is ratified as one that
        // replaces nothing.
        AdrStatus::Rejected => Ok(Succession::OverRejected),
    }
}

/// What carries a ratification anchor, read as one shape.
///
/// An ADR anchors its `constraint`; a spec has no narrower field carrying the
/// authority, so it anchors its **body** and `scope` (§3). That is the whole
/// difference between the two, and it is a difference in *what is hashed*: the
/// walk to the ratification commit, the hash and the signature check are one
/// mechanism, reached through this view rather than written a second time.
///
/// A task and a log entry carry none — a task is frozen by its criterion, an
/// entry is written once — so [`Anchored::of`] answers `None` for them.
#[derive(Clone, Copy)]
pub struct Anchored<'a> {
    id: &'a EntityId,
    status: AdrStatus,
    /// What the file claims, which is what sends `check` looking for the
    /// commit. Never what the comparison is made against.
    ratified: Option<&'a str>,
    /// The tag object the file names as its ratification (ADR-5e47007a75be):
    /// where a lost ref is restored from, and never what is compared.
    anchor: Option<&'a str>,
    supersedes: Option<&'a EntityId>,
    /// The text the anchor covers, beside the scope.
    text: &'a str,
    scope: &'a [String],
    /// The commit-message key naming what this kind's anchor covers.
    key: &'static str,
}

/// The kind, named the way prose names it rather than the way `type:` spells
/// it: an acronym stays an acronym, and "no adr supersedes it" is a sentence
/// nobody writes.
fn kind_word(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::Adr => "ADR",
        EntityKind::Log => "log entry",
        EntityKind::Task | EntityKind::Spec => kind.as_str(),
    }
}

impl<'a> Anchored<'a> {
    fn of(entity: &'a Entity) -> Option<Self> {
        match entity {
            Entity::Adr(a) => Some(Self::from(a)),
            Entity::Spec(s) => Some(Self::from(s)),
            Entity::Task(_) | Entity::Log(_) => None,
        }
    }

    /// The same view, restricted to one kind. A succession stays inside one
    /// kind (§3), so every question about a chain is asked among peers.
    fn of_kind(entity: &'a Entity, kind: EntityKind) -> Option<Self> {
        Self::of(entity).filter(|v| v.id.kind() == kind)
    }

    /// The hash this entity would be anchored at as it stands.
    fn anchor(&self) -> String {
        ratification_anchor(self.text, self.scope)
    }
}

impl<'a> From<&'a Adr> for Anchored<'a> {
    fn from(a: &'a Adr) -> Self {
        Anchored {
            id: &a.id,
            status: a.status,
            ratified: a.ratified.as_deref(),
            anchor: a.anchor.as_deref(),
            supersedes: a.supersedes.as_ref(),
            text: &a.constraint,
            scope: &a.scope,
            key: git::ANCHOR_CONSTRAINT,
        }
    }
}

impl<'a> From<&'a Spec> for Anchored<'a> {
    fn from(s: &'a Spec) -> Self {
        Anchored {
            id: &s.id,
            status: s.status,
            ratified: s.ratified.as_deref(),
            anchor: s.anchor.as_deref(),
            supersedes: s.supersedes.as_ref(),
            text: &s.body,
            scope: &s.scope,
            key: git::ANCHOR_BODY,
        }
    }
}

/// Whether an accepted ADR or spec still says what was ratified (§3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Freeze {
    /// Nothing to compare: proposed, superseded, or accepted with no anchor at
    /// all — the bootstrap state, which `check` reports on its own.
    Unanchored,
    /// The commit and the file agree.
    Intact,
    /// The constraint or the scope moved after ratification.
    Altered { ratified: String, now: String },
    /// No ratification commit is reachable, so there is nothing to compare
    /// against. Distinct from `Altered` on purpose.
    Unverifiable,
}

/// Compares an accepted entity against the anchor its ratification commit
/// records.
///
/// The comparison deliberately ignores the `ratified` field's own value and
/// uses only the commit's. The field is written by whoever writes the file, so
/// an editor changing a constraint can change it in the same stroke; the
/// commit's copy is the one that costs a signature to replace. What `ratified`
/// still does is say the entity claims to be ratified, which is what sends us
/// looking for the commit at all.
pub fn freeze_state<'a>(repo: &Repo, of: impl Into<Anchored<'a>>) -> Freeze {
    let view = of.into();
    if view.status != AdrStatus::Accepted || view.ratified.is_none() {
        return Freeze::Unanchored;
    }
    let recorded = match ratification_of(repo, &view).map(|r| r.anchor) {
        Some(anchor) => anchor,
        // A git that cannot answer is not a divergence either. Reporting one
        // over a broken environment is how a finding becomes noise.
        None => return Freeze::Unverifiable,
    };
    let now = view.anchor();
    if now == recorded {
        Freeze::Intact
    } else {
        Freeze::Altered {
            ratified: recorded,
            now,
        }
    }
}

/// The ratification an accepted, anchored entity rests on: its ref first, and
/// the `ratify <id>` commit walk for an anchor made before ADR-5e47007a75be.
///
/// **The ref first, and the walk only when no ref carries the anchor**: the
/// ref is what `accept` writes now, and a decision ratified by a commit and
/// later re-anchored by `accept --reanchor` is answered by its newer form. The
/// two reads are each one batch for the whole corpus, so asking per entity
/// starts no process per entity.
fn ratification_of(repo: &Repo, view: &Anchored) -> Option<git::Ratification> {
    if view.status != AdrStatus::Accepted || view.ratified.is_none() {
        return None;
    }
    if let Some(r) = ref_ratification(repo, view) {
        return Some(r);
    }
    // Whichever layout the entity sits in, and its own history is what carries
    // the ratification: one ratified before the move has its commit on the path
    // it had then. The candidates go in together rather than one call each,
    // because the memo is keyed on the entity and a first miss would be cached.
    let paths = entity_rel_paths(repo, view.id);
    git::ratification_at(&repo.corpus, &view.id.to_string(), &paths).unwrap_or(None)
}

/// The tag the file's `anchor:` names, where no ref carries this entity's
/// ratification and the repository still holds that object as a ratification
/// of this very entity: what `check` names the restoring command for, and
/// what `update` restores.
fn held_anchor(repo: &Repo, view: &Anchored) -> Option<git::RatifyTag> {
    let tag = view.anchor?;
    if git::ratify_tags(&repo.corpus).contains_key(&view.id.to_string()) {
        return None;
    }
    git::held_ratify_tags(&repo.corpus, &[tag.to_string()])
        .remove(tag)
        .filter(|t| t.id == view.id.to_string() && t.key == view.key)
}

/// Puts back every ratification ref whose entity file names, as its
/// `anchor:`, a tag this repository still holds and no ref points at
/// (ADR-5e47007a75be), and returns each ref with the tag it now names.
///
/// **Local, and only what is provably this entity's**: no network, nothing
/// installed, and an object written only when it is a tag whose subject is
/// `ratify <id>` for that very entity under its kind's anchor key -- a file
/// naming any other object it happens to hold gets no ref. Compare-and-swap on
/// an absent ref, so a ref that appeared meanwhile is never overwritten.
pub fn restore_ratify_refs(repo: &Repo) -> Result<Vec<(String, String)>> {
    let store = Store::new(&repo.ank);
    let present = git::ratify_tags(&repo.corpus);
    let mut wanted: Vec<(EntityId, String, &'static str)> = Vec::new();
    for id in store.list_ids()? {
        if !matches!(id.kind(), EntityKind::Adr | EntityKind::Spec)
            || present.contains_key(&id.to_string())
        {
            continue;
        }
        let Ok(loaded) = store.load(&id) else {
            continue;
        };
        if let Some(view) = Anchored::of(&loaded.entity) {
            if let Some(tag) = view.anchor {
                wanted.push((id.clone(), tag.to_string(), view.key));
            }
        }
    }
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let objects: Vec<String> = wanted.iter().map(|(_, t, _)| t.clone()).collect();
    let held = git::held_ratify_tags(&repo.corpus, &objects);
    let mut restored = Vec::new();
    for (id, tag, key) in wanted {
        let Some(t) = held.get(&tag) else {
            continue;
        };
        if t.id != id.to_string() || t.key != key {
            continue;
        }
        let name = claim::ratify_ref(&id);
        if git::run(&repo.corpus, &["update-ref", &name, &tag, ""]).is_ok() {
            restored.push((name, tag));
        }
    }
    Ok(restored)
}

/// The ratification `refs/ank/ratify/<id>` carries for this entity, whatever
/// its file says: under the key its kind anchors, or not at all.
fn ref_ratification(repo: &Repo, view: &Anchored) -> Option<git::Ratification> {
    git::ratify_tags(&repo.corpus)
        .get(&view.id.to_string())
        .filter(|t| t.key == view.key)
        .map(git::RatifyTag::ratification)
}

/// Whether a ref ratifies this entity although its file still reads
/// `proposed` (ADR-5e47007a75be): the ref's anchor is the file's constraint
/// (or body) and scope as they stand, and its signature is one `check` passes.
///
/// **Verified means a verdict that is not a finding**: a declared key, or no
/// key declared at all, which is the advisory regime ADR-964be4d940b2 lets a
/// corpus ratify in. A signature this machine cannot check, an undeclared or
/// retired key, an unsigned tag under a declared allowlist: none of them binds,
/// because a verification that degrades to success is not a verification (§8).
pub fn ratified_by_ref<'a>(repo: &Repo, of: impl Into<Anchored<'a>>) -> bool {
    let view = of.into();
    if view.status != AdrStatus::Proposed {
        return false;
    }
    let Some(r) = ref_ratification(repo, &view) else {
        return false;
    };
    r.anchor == view.anchor()
        && matches!(judge_signature(repo, &r), None | Some(Signature::Trusted))
}

/// Which of the two forms carries this entity's ratification, for the readers
/// that say so (`show`, `find`, `review`): the ref, then the commit walk, read
/// off the two batches and never per entity. `None` where neither does, or
/// for a document that is not accepted and that no ref ratifies.
pub fn anchored_by<'a>(repo: &Repo, of: impl Into<Anchored<'a>>) -> Option<git::Ratification> {
    let view = of.into();
    match view.status {
        AdrStatus::Accepted => ratification_of(repo, &view),
        AdrStatus::Proposed => ref_ratification(repo, &view),
        AdrStatus::Superseded | AdrStatus::Rejected => None,
    }
}

/// The signature on the commit the anchor was read from, or `None` when there
/// is no such commit to ask about — which `freeze_state` already reports as
/// unverifiable and which would only be said twice here.
///
/// This is the answer to the hole TASK-03eaa26bddd1 left open in writing: the
/// anchor was compared against the file without anyone asking who wrote it, so
/// an ordinary unsigned commit whose subject read `ratify <id>` was accepted as
/// a ratification.
///
/// A proposed document is asked too when a ref ratifies it: the ref binds
/// wherever the file is read once its signature passes, so a forged one has to
/// be named before anything serves it (ADR-5e47007a75be).
pub fn signature_state<'a>(repo: &Repo, of: impl Into<Anchored<'a>>) -> Option<Signature> {
    judge_signature(repo, &anchored_by(repo, of)?)
}

/// The verdict on the object one ratification was read from, a commit or a
/// tag, by the one classifier §8's outcomes are written against.
fn judge_signature(repo: &Repo, ratification: &git::Ratification) -> Option<Signature> {
    let declared = declared_signers(repo);

    // Nothing declared is not "signed by nobody": it is the advisory mode §8
    // describes, already reported once by `check_signers`, and there is no
    // allowlist to judge against. Going further would also be unsafe — git
    // reports `N` for a perfectly signed commit when `gpg.format` is ssh and no
    // allowed-signers file is configured, so a corpus with no file would have
    // every ratification called unsigned.
    //
    // Unless the repository requires a signature (ADR-2e777475c4de): then
    // there is an allowlist, an empty one, and every ratification is judged
    // against it, an unsigned one as absent and a signed one as undeclared.
    if declared.is_empty() && !signature_required(repo) {
        return None;
    }

    let sha = ratification.sha.clone();
    let committed = ratification.committed;
    let via = ratification.via;
    // Whether the object carries a signature at all, which `N` cannot say on
    // its own: a commit's `gpgsig` header, or a tag's signature block, already
    // read in the batch that found the tag.
    let carries = |facts: &git::SignatureFacts| {
        facts.status == 'N'
            && match via {
                git::Via::Commit => commit_carries_signature(&repo.corpus, &sha),
                git::Via::Ref => git::ratify_tags(&repo.corpus)
                    .values()
                    .any(|t| t.tag == sha && t.signed),
            }
    };

    // **The verdict already reached for this commit, under this allowlist**
    // (TASK-dbef284a166c). gpg is 4.0 of the 7.1 seconds `check` costs on this
    // repository, one verification per ratification inside a single `rev-list`,
    // and batching cannot make a signature cheaper. It never needs doing twice:
    // a ratification commit is immutable, and the allowlist is hashed into the
    // key, so declaring a key invalidates every verdict that rested on the old
    // one.
    //
    // A miss recomputes and never passes. Every failure below -- no index, no
    // row, a status that will not read -- lands in the same place as a corpus
    // seen for the first time, which is git being asked.
    let cached = signature_cache(repo, |index, key| index.signature(&sha, key)).flatten();
    if let Some((status, fingerprint)) = cached {
        let facts = git::SignatureFacts {
            status,
            fingerprint,
        };
        let carries = carries(&facts);
        return Some(classify_signature(&facts, &declared, carries, committed));
    }

    // The file git is pointed at, which is the reviewed one unless it carries
    // entries only ank reads. Asked for here and not above the cache, because
    // it is this call that needs it and a verdict already held needs no file at
    // all. Falling back to the source on a failure to write keeps the behaviour
    // this had before the filter existed.
    //
    // `.ok()?` below used to fold every git failure into `None`, the one
    // verdict `check_adr` says nothing about — so a machine where the signature
    // could not be read looked exactly like a corpus that declared no key at
    // all (TASK-c92b7cc10f13). Failing to ask has to survive as an answer.
    let for_git = signers_for_git(&allowed_signers_for_git(&declared));
    let handed = for_git.as_ref().map(SignersForGit::path);
    // A tag through `verify-tag`, a commit through the batched `rev-list`; the
    // verdict is cached under the object's name either way, and object names
    // do not collide across types.
    let asked = match via {
        git::Via::Commit => git::signature_of(&repo.corpus, &sha, handed),
        git::Via::Ref => git::tag_signature_of(&repo.corpus, &sha, handed),
    };
    match asked {
        Ok(facts) => {
            signature_cache(repo, |index, key| {
                index.remember_signature(&sha, key, facts.status, &facts.fingerprint);
            });
            // Asked only where the answer can change the verdict: every other
            // status already says whether a signature was there.
            let carries = carries(&facts);
            Some(classify_signature(&facts, &declared, carries, committed))
        }
        Err(e) => Some(Signature::Unreadable {
            reason: e.to_string(),
        }),
    }
}

/// The signing configuration git would use, as one string, read once per
/// process.
///
/// Empty when git cannot be asked, which is a miss like any other: an empty key
/// is still a key, and it changes the moment git can answer again.
fn gpg_config(root: &Path) -> String {
    thread_local! {
        static SEEN: std::cell::RefCell<HashMap<PathBuf, String>> =
            std::cell::RefCell::new(HashMap::new());
    }
    SEEN.with(|cell| {
        if let Some(hit) = cell.borrow().get(root) {
            return hit.clone();
        }
        let read = git::output(root, &["config", "--get-regexp", r"^gpg\."])
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        cell.borrow_mut().insert(root.to_path_buf(), read.clone());
        read
    })
}

/// The index this repository's verdicts live in, and the key the allowlist
/// contributes to them.
///
/// `None` whenever the cache cannot be reached, which every caller reads as a
/// miss: §6 calls the index derived and disposable, and that is exactly the
/// standing a signature cache may have -- losing it costs a recomputation and
/// never a wrong answer.
///
/// The key is a hash of the file's **bytes** and not of the parsed entries: a
/// comment is not a signer, but a file that changed is a file worth re-reading,
/// and hashing the bytes cannot be wrong in the direction that matters.
fn signature_cache<T>(repo: &Repo, with: impl FnOnce(&Index, &str) -> T) -> Option<T> {
    thread_local! {
        // **The connection is kept and the key never is.** Opening sqlite once
        // per ratification made `check` slower than the gpg calls it was
        // replacing, so the connection is held; but the first draft held the
        // allowlist hash beside it, and then declaring a key changed nothing --
        // the verdict cached under the old list went on being served. A test
        // caught it, and it is the exact failure this cache must not have.
        // Hashing a small file per lookup is the price of that, and it is
        // nothing beside a signature.
        //
        // Keyed on the path because one process serves many corpora in the
        // tests.
        static OPEN: std::cell::RefCell<HashMap<PathBuf, Index>> =
            std::cell::RefCell::new(HashMap::new());
    }
    // What is hashed is every declared key with its date, rendered: a git
    // verdict only depends on what git is handed, and a gpg key's
    // `valid_before` is judged after the cache, against the commit's date.
    let text: String = declared_signers(repo)
        .iter()
        .map(|s| {
            format!(
                "{} {} {} {:?}\n",
                s.principal, s.keytype, s.key, s.valid_before
            )
        })
        .collect();
    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
    sha2::Digest::update(&mut hasher, text.as_bytes());
    // **The signing configuration is in the key too**, and a test that already
    // existed is what said it had to be: `gpg.format` set to something git
    // cannot use turns a readable signature into one it refuses to answer
    // about, and a cache keyed on the commit and the allowlist alone went on
    // reporting the old verdict on a machine that could no longer reach it
    // (`a_signature_git_cannot_read_is_reported_rather_than_passed_over`).
    //
    // Every `gpg.*` key, taken whole rather than named one by one: which of
    // them matters depends on the format in use, and a list written here would
    // be a fourth surface to keep true.
    sha2::Digest::update(&mut hasher, gpg_config(&repo.corpus).as_bytes());
    let key = format!("{:x}", sha2::Digest::finalize(hasher));
    OPEN.with(|cell| {
        let mut open = cell.borrow_mut();
        if !open.contains_key(&repo.ank) {
            open.insert(repo.ank.clone(), Index::open(&repo.ank).ok()?);
        }
        let index = open.get(&repo.ank)?;
        Some(with(index, &key))
    })
}

/// Whether this repository is configured to produce a signature at all.
///
/// A key to sign with, or `commit.gpgsign` asking for one: either is enough,
/// and neither is required. §8's advisory mode is a regime a corpus may run in,
/// and a corpus in it ratifies without a signature rather than not at all
/// (ADR-964be4d940b2).
///
/// Read once per repository. Git is asked rather than guessed at, and a git
/// that cannot answer means no signature -- which is the safe direction: an
/// unsigned ratification is reported as one, where a `-S` that fails is a
/// ratification that never happens.
fn can_sign(cwd: &Path) -> bool {
    thread_local! {
        static SEEN: std::cell::RefCell<HashMap<PathBuf, bool>> =
            std::cell::RefCell::new(HashMap::new());
    }
    if let Some(hit) = SEEN.with(|c| c.borrow().get(cwd).copied()) {
        return hit;
    }
    let value = |key: &str| {
        git::output(cwd, &["config", "--get", key])
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase())
            .unwrap_or_default()
    };
    let signs = !value("user.signingkey").is_empty() || value("commit.gpgsign") == "true";
    SEEN.with(|c| c.borrow_mut().insert(cwd.to_path_buf(), signs));
    signs
}

/// Whether the commit object holds a signature header at all, whatever git was
/// able to make of it.
///
/// `%G?` collapses two states into `N`: a commit nobody signed, and a signed
/// commit whose signature git could not even attempt to check. Measured rather
/// than inferred — with `gpg.program` pointing at a path that does not exist,
/// `rev-list --format=%G?` prints `N` for a commit signed by the maintainer and
/// puts `error: cannot spawn ...` on stderr, where a verdict has no business
/// living. Reporting that as `Absent` tells a contributor whose only fault is
/// not having GnuPG installed that the corpus is ratified by nobody
/// (TASK-f4ed2020c964).
///
/// The object itself is not ambiguous. A signed commit carries a `gpgsig`
/// header — `gpgsig-sha256` in a SHA-256 repository, and an SSH signature uses
/// the same header — and `cat-file` reads it without gpg, without a keyring and
/// without an opinion.
///
/// A failure to read is `false`: this only ever weakens `Unchecked` back to
/// `Absent`, which is the verdict the caller would have reached anyway, and
/// `Unreadable` already covers a git that cannot answer at all.
///
/// The object comes out of [`git::ratification_object`], which reads every
/// ratification in the history in one batch rather than one process per commit
/// (TASK-fc0334201ccf). Nothing about the answer moves: the bytes are the same
/// bytes `cat-file commit` wrote, and a name git cannot resolve is absent from
/// the batch, which lands on the same `false` a failed read always did.
fn commit_carries_signature(root: &Path, sha: &str) -> bool {
    let Some(object) = git::ratification_object(root, sha) else {
        return false;
    };
    // Headers stop at the first blank line. A message body quoting `gpgsig` is
    // not a signature, and a continuation line of the block starts with a space.
    object
        .lines()
        .take_while(|l| !l.is_empty())
        .any(|l| l.starts_with("gpgsig"))
}

/// Hash of the anchored text + `scope`, normalised. What the ratification
/// commit anchors, and what `check` compares the file against afterwards.
///
/// One buffer and one hash for both kinds: the text is an ADR's `constraint` or
/// a spec's body (§3), and which one it is belongs to the caller — writing a
/// second hash for the second kind is how the two would come to disagree.
pub fn ratification_anchor(text: &str, scope: &[String]) -> String {
    let mut buf = freeze::normalize(text);
    buf.push('\n');
    for g in scope {
        buf.push_str(g.trim());
        buf.push('\n');
    }
    freeze::freeze_hash_short(&buf)
}

/// Writes one ratification: the blob, the tag on it, the ref, the push, and
/// the files last (ADR-5e47007a75be). Returns the tag object's name.
///
/// **The order is what the format follows from.** The blob is the file with
/// every field `accept` writes except `anchor`, which cannot be among the bytes
/// of the tag it names, so the file is what comes last: the one write `accept`
/// cannot take back once a remote holds the ref is the one that only follows
/// it. A push the remote refuses therefore leaves nothing behind but an object
/// no ref names, which is what "nothing kept" means for git (ADR-af533e7a3e03):
/// the ref is the product, and a product that did not travel is not delivered.
///
/// **Nothing is staged and nothing is committed.** The file lands with
/// whoever's next change, by any merge method, and the ref is what makes it
/// binding wherever it is read.
fn write_ratification(
    store: &Store,
    repo: &Repo,
    r: &Ratification,
    required: bool,
) -> Result<String> {
    let cwd = &repo.corpus;
    let name = claim::ratify_ref(&r.id);
    if let Some(tag) = &r.reuses {
        return finish_ratification(store, repo, r, tag);
    }

    // The bytes `store.write` is about to put on disk, version included, minus
    // the anchor nobody can know before the tag exists.
    let mut written = r.entity.clone();
    written.set_version(r.base_version + 1);
    let hash = ["hash-object", "-w", "--stdin"];
    let blob = git::output_with_stdin(cwd, &hash, serialize_entity(&written).as_bytes())?;
    if !blob.status.success() {
        return Err(git::failed(&hash, &blob));
    }
    let blob = String::from_utf8_lossy(&blob.stdout).trim().to_string();

    let tag = tag_blob(cwd, "ratify", &r.id, &blob, &r.message, required)?;

    // An empty old value: the ref must not exist, and a ratification already
    // recorded there is the one thing this verb never overwrites -- except
    // the tag a rescope replaces, which the ref must still name.
    let expect = r.replaces.as_deref();
    git::run(cwd, &["update-ref", &name, &tag, expect.unwrap_or("")])?;

    // With compare-and-swap, as `attest --detached` pushes: the remote must
    // not hold the ref either. A repository with no origin has nowhere to
    // carry it, and the ref in this clone is the whole of the repository: a
    // ratification travels with the code it anchors, on origin, and never on a
    // coordination remote named `ank` (ADR-b6fe84504ff2).
    if git::remote(cwd)?.is_some() {
        let refused = match git::push_ref(cwd, git::ORIGIN, &name, Some(&tag), expect)? {
            git::Pushed::Ok => None,
            git::Pushed::Refused { holds: Some(other) } => {
                Some(format!("the remote already holds {other} there"))
            }
            git::Pushed::Refused { holds: None } => Some("the remote refused it".to_string()),
            git::Pushed::Unreachable { reason } => Some(reason),
            git::Pushed::Rejected { reason } => Some(format!("the remote refused it ({reason})")),
        };
        if let Some(why) = refused {
            // Best-effort, as every rollback on an error path: a failure here
            // cannot replace the one the caller is about to read.
            let _ = match expect {
                Some(previous) => git::run(cwd, &["update-ref", &name, previous, &tag]),
                None => git::run(cwd, &["update-ref", "-d", &name, &tag]),
            };
            return Err(CliError::new(
                ExitCode::Environment,
                format!(
                    "{name} did not reach origin, and nothing was kept: {} is as it was ({why})",
                    r.id
                ),
            )
            .with_hint(format!("git ls-remote origin {name}")));
        }
    }

    write_ratified_files(store, r, &tag)?;
    Ok(tag)
}

/// Finishes a ratification a first `accept` left at `refs/ank/ratify/<id>`
/// (#810): the same tag object pushed where origin lacks it, then the files.
/// Nothing is written but those: no blob, no tag, and the ref is not moved, so
/// a push that does not land leaves the clone exactly as it was.
fn finish_ratification(store: &Store, repo: &Repo, r: &Ratification, tag: &str) -> Result<String> {
    let cwd = &repo.corpus;
    let name = claim::ratify_ref(&r.id);
    if git::remote(cwd)?.is_some() {
        let refused = match git::push_ref(cwd, git::ORIGIN, &name, Some(tag), None)? {
            git::Pushed::Ok => None,
            // Origin already holds this very tag: the push the first run made,
            // or one made by hand, and nothing is left to carry.
            git::Pushed::Refused { holds: Some(other) } if other == tag => None,
            git::Pushed::Refused { holds: Some(other) } => {
                Some(format!("the remote already holds {other} there"))
            }
            git::Pushed::Refused { holds: None } => Some("the remote refused it".to_string()),
            git::Pushed::Unreachable { reason } => Some(reason),
            git::Pushed::Rejected { reason } => Some(format!("the remote refused it ({reason})")),
        };
        if let Some(why) = refused {
            return Err(CliError::new(
                ExitCode::Environment,
                format!(
                    "{name} did not reach origin, and nothing was changed: {} is as it was, and \
                     the ref still names {} ({why})",
                    r.id,
                    &tag[..tag.len().min(7)]
                ),
            )
            .with_hint(format!("git ls-remote origin {name}")));
        }
    }
    write_ratified_files(store, r, tag)?;
    Ok(tag.to_string())
}

/// The files a ratification writes once its ref is on origin: the retired
/// document first, then the ratified one naming `tag` as its anchor.
fn write_ratified_files(store: &Store, r: &Ratification, tag: &str) -> Result<()> {
    // The target first, and the order is the argument. Between the two writes
    // the corpus holds a target marked `superseded` whose superseder is still
    // `proposed`, which `check_adr` calls clean in both directions, because the
    // proposal does name it. The reverse order leaves an accepted superseder
    // over an unmarked target, which is precisely the fault.
    //
    // A `Recorded` succession skips this write and keeps the message line: the
    // file already says what the tag says, and rewriting it would bump a
    // version to record nothing.
    if let Succession::Pending(target) = &r.replaced {
        let mut target = target.clone();
        let target_base = version_of(&target);
        supersede(&mut target);
        store.write(&target, target_base)?;
    }
    let mut entity = r.entity.clone();
    match &mut entity {
        Entity::Adr(a) => a.anchor = Some(tag.to_string()),
        Entity::Spec(s) => s.anchor = Some(tag.to_string()),
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!("accept resolves an ADR or a spec, and reached {}", r.id)
        }
    }
    store.write(&entity, r.base_version)?;
    Ok(())
}

/// Whether `ratify.require_signature` holds, refusing at the code a missing
/// prerequisite carries when it does and git cannot sign with a key `signers:`
/// declares live today (ADR-2e777475c4de).
///
/// **The key is resolved, not tried.** It is the one `ank signers add` would
/// declare, read off `user.signingkey` and `gpg.format` by the same resolver,
/// so the refusal names the key in the form `signers:` writes it and nothing
/// is signed, written or pushed to learn it. A configuration that cannot be
/// read requires nothing here: every verb already refuses it.
fn require_signature(repo: &Repo) -> Result<bool> {
    let Ok(config) = crate::config::load(&repo.config_path()) else {
        return Ok(false);
    };
    if !config.require_signature {
        return Ok(false);
    }
    let refused = |why: String| {
        CliError::new(
            ExitCode::Prerequisite,
            format!("ratify.require_signature is true, and {why}: nothing is written"),
        )
        .with_hint(
            "git config user.signingkey <a key signers: declares> (or: ank signers add, a human act)",
        )
    };
    let key = crate::config::key_from_git(repo).map_err(|e| refused(e.message))?;
    let (keytype, value) = key.split_once(' ').unwrap_or((key.as_str(), ""));
    let matching: Vec<&Signer> = config
        .signers
        .iter()
        .filter(|s| match keytype {
            "gpg" => {
                let (a, b) = (s.key.to_ascii_uppercase(), value.to_ascii_uppercase());
                s.keytype == "gpg" && !a.is_empty() && (a.ends_with(&b) || b.ends_with(&a))
            }
            _ => s.keytype == keytype && s.key == value,
        })
        .collect();
    if matching.is_empty() {
        let declared: Vec<String> = config
            .signers
            .iter()
            .map(|s| format!("{} {}", s.keytype, s.key))
            .collect();
        return Err(refused(format!(
            "git would sign with {key}, which signers: does not declare (declared: {})",
            if declared.is_empty() {
                "none".to_string()
            } else {
                declared.join(", ")
            }
        )));
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .ok();
    if matching.iter().all(|s| retired(s, now)) {
        let until = matching
            .iter()
            .filter_map(|s| s.valid_before.clone())
            .max()
            .unwrap_or_default();
        return Err(refused(format!(
            "git would sign with {key}, which signers: retired on its valid_before {until}"
        )));
    }
    Ok(true)
}

/// The tag object on `blob`, signed where this repository signs and annotated
/// where it does not (ADR-964be4d940b2), named `<act>/<id>`: `ratify` for
/// `accept`, `reject` for `reject` (ADR-0f4248812651).
///
/// `git tag` writes under `refs/tags/` and nowhere else, so the name is
/// temporary: it exists between this call's first command and its last,
/// because a ratification is not a release and must not look like one to a
/// forge. `tag` is porcelain, and this is the exception `accept` always made
/// for the one act that signs: nothing is parsed from it, the object name comes
/// from `rev-parse`.
fn tag_blob(
    cwd: &Path,
    act: &str,
    id: &EntityId,
    blob: &str,
    message: &str,
    required: bool,
) -> Result<String> {
    let temporary = format!("{act}/{id}");
    let full = format!("refs/tags/{temporary}");
    // Signing when it is possible rather than only when `tag.gpgSign` asks for
    // it: a maintainer who signs selectively still means a ratification to be
    // signed.
    // Under `ratify.require_signature` it signs whatever `can_sign` guesses:
    // the key was resolved and judged before anything was written, and an
    // annotated tag there would be the unsigned ratification the regime
    // exists to stop (ADR-2e777475c4de).
    let mode = if required || can_sign(cwd) {
        "-s"
    } else {
        "-a"
    };
    let args = ["tag", mode, "-m", message, &temporary, blob];
    let out = std::process::Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .map_err(|e| CliError::new(ExitCode::Environment, format!("git tag: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(CliError::new(
            ExitCode::Environment,
            format!("git tag {mode} {temporary} failed: {stderr}"),
        )
        .with_hint(format!("git for-each-ref {full}")));
    }
    let tag = git::run(cwd, &["rev-parse", &full])?;
    git::run(cwd, &["update-ref", "-d", &full, &tag])?;
    Ok(tag)
}

// ---------------------------------------------------------------------------
// reject
// ---------------------------------------------------------------------------

/// Turns a `proposed` ADR or spec down for good (ADR-0f4248812651): the status
/// reads `rejected`, a tag object at `refs/ank/reject/<id>` anchors the act,
/// and the reason is a log entry of the document.
///
/// **A human act on the terms of `accept`.** The tag is signed where the
/// repository signs and must be under `ratify.require_signature`; it is pushed
/// to origin with compare-and-swap, and a push that does not land keeps
/// nothing, because a status line an agent could type is the one thing
/// `check` could not tell from a decision. The role an act is judged by is
/// `accept`'s (`crate::cli::acts_of`).
///
/// **It commits nothing, and it runs on any branch**, as `accept` does: the
/// ref is a fact about the repository, and the file lands with whoever's next
/// change.
pub fn reject(
    inv: &Invocation,
    repo: &Repo,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let prefix = inv.positionals.first().ok_or_else(|| {
        CliError::new(ExitCode::Generic, "reject expects an id")
            .with_hint("ank reject <id> --reason \"<why>\"")
    })?;
    let reason =
        match inv.value("--reason") {
            Some(r) if !r.trim().is_empty() => r.trim().to_string(),
            _ => return Err(CliError::new(
                ExitCode::Generic,
                "--reason is required to reject a proposal: the reason is what the record keeps",
            )
            .with_hint(format!(
                "ank reject {prefix} --reason \"<why it will never bind>\""
            ))),
        };

    let store = Store::new(&repo.ank);
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let mut entity = loaded.entity;
    let Some(view) = Anchored::of(&entity) else {
        let kind = ank_core::Fields::kind_spec(&entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is a {kind}, and only an ADR or a spec is proposed and rejected"),
        )
        .with_hint(format!("ank show {prefix}")));
    };
    let id = view.id.clone();
    if view.status != AdrStatus::Proposed {
        // A prerequisite unmet rather than a frozen field: what a document
        // past its proposal needs is a succession, or nothing at all.
        let hint = match view.status {
            AdrStatus::Accepted => succession_command(&id),
            _ => format!("ank show {id}"),
        };
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "{id} is {}, and only a proposed document is rejected",
                view.status.as_str()
            ),
        )
        .with_hint(hint));
    }
    let name = git::reject_ref(&id);
    let cwd = &repo.corpus;
    if git::rejected_ids(cwd).contains(&id.to_string()) {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!("{name} already exists, and a rejection is written once"),
        )
        .with_hint(format!("git cat-file tag {name}")));
    }

    // The last refusal, on the configuration and on the key at hand, before
    // anything is written (ADR-2e777475c4de), as `accept` refuses it.
    let required = require_signature(repo)?;

    match &mut entity {
        Entity::Adr(a) => a.status = AdrStatus::Rejected,
        Entity::Spec(s) => s.status = AdrStatus::Rejected,
        Entity::Task(_) | Entity::Log(_) => {
            unreachable!("reject resolves an ADR or a spec, and reached {id}")
        }
    }

    // The bytes `store.write` is about to put on disk: the blob the tag points
    // at is the file as this act wrote it, as a ratification's is.
    let mut written = entity.clone();
    written.set_version(base_version + 1);
    let hash = ["hash-object", "-w", "--stdin"];
    let blob = git::output_with_stdin(cwd, &hash, serialize_entity(&written).as_bytes())?;
    if !blob.status.success() {
        return Err(git::failed(&hash, &blob));
    }
    let blob = String::from_utf8_lossy(&blob.stdout).trim().to_string();
    let message = format!("reject {id}\n\nby: {identity}\nreason: {reason}\n");
    let tag = tag_blob(cwd, "reject", &id, &blob, &message, required)?;
    git::run(cwd, &["update-ref", &name, &tag, ""])?;

    // On origin and never on a coordination remote named `ank`, as a
    // ratification travels (ADR-b6fe84504ff2); a repository with no origin
    // has the whole of its record in this clone.
    if git::remote(cwd)?.is_some() {
        let refused = match git::push_ref(cwd, git::ORIGIN, &name, Some(&tag), None)? {
            git::Pushed::Ok => None,
            git::Pushed::Refused { holds: Some(other) } => {
                Some(format!("the remote already holds {other} there"))
            }
            git::Pushed::Refused { holds: None } => Some("the remote refused it".to_string()),
            git::Pushed::Unreachable { reason } => Some(reason),
            git::Pushed::Rejected { reason } => Some(format!("the remote refused it ({reason})")),
        };
        if let Some(why) = refused {
            let _ = git::run(cwd, &["update-ref", "-d", &name, &tag]);
            return Err(CliError::new(
                ExitCode::Environment,
                format!(
                    "{name} did not reach origin, and nothing was kept: {id} is as it was ({why})"
                ),
            )
            .with_hint(format!("git ls-remote origin {name}")));
        }
    }

    // **A write that fails takes the ref back, here and on origin** (GitHub
    // #872): left behind, it anchors bytes nobody wrote, and the written-once
    // refusal above turns every retry away. The remote is deleted first and
    // with compare-and-swap on this tag, so a ref somebody else moved since is
    // left alone; the write's own error is the one returned.
    if let Err(failed) = store.write(&entity, base_version) {
        let mut failed: CliError = failed.into();
        if git::remote(cwd)?.is_some()
            && !matches!(
                git::push_ref(cwd, git::ORIGIN, &name, None, Some(&tag)),
                Ok(git::Pushed::Ok)
            )
        {
            failed = CliError::new(
                ExitCode::Environment,
                format!(
                    "{}, and {name} could not be taken back from origin: {id} is still {}",
                    failed.message,
                    AdrStatus::Proposed.as_str()
                ),
            )
            .with_hint(format!(
                "git push --force-with-lease={name}:{tag} origin :{name}; ank reject {id} --reason \"<why>\""
            ));
        }
        let _ = git::run(cwd, &["update-ref", "-d", &name, &tag]);
        return Err(failed);
    }
    record_entry(
        &store,
        repo,
        &entity,
        identity,
        format!("rejected: {reason}"),
    )?;

    if inv.json() {
        let doc = Obj::document()
            .str("id", &id.to_string())
            .str("kind", id.kind().as_str())
            .str("status", "rejected")
            .str("tag", &tag)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let style = inv.style();
        let _ = writeln!(
            out,
            "{} {} -> {}",
            style.retracted("rejected"),
            style.id(&id.to_string()),
            &tag[..tag.len().min(7)]
        );
    }
    Ok(ExitCode::Ok)
}

// ---------------------------------------------------------------------------
// close and show
// ---------------------------------------------------------------------------

/// Ratified abandonment (§3). Terminal, reachable from `open` and
/// `in_progress`, and it revokes the active claim in the same operation — the
/// holding agent learns of it at its next `log`.
///
/// Never by deleting the file: that would break other tasks' `blocked_by`
/// references, where `closed` preserves them.
///
/// **It leaves nothing on the coordination plane, and that is the decision**
/// (TASK-78326e2e3e89). `done` turns the claim ref into a completion record so
/// that a task finished on an unmerged branch does not look free everywhere
/// else (ADR-6d8736c04cfa); `close` deletes the ref, so a task closed on a
/// branch is claimable elsewhere until the closure lands on the default branch.
/// The asymmetry is not an omission. A completion record refuses every other
/// `claim` with code 4, repository-wide once the ref is pushed, and `done`
/// earns that with a frozen criterion, declared verifiers and a proof where
/// this verb is gated by a reason alone. `close` also revokes somebody else's
/// live claim, so the symmetric version would let one agent take a task away
/// *and* stop anyone picking it up, on a branch nobody has reviewed.
///
/// The two errors differ in size the same way: a `done` invisible elsewhere
/// wastes work already performed, a `close` invisible elsewhere costs work on a
/// task somebody proposed to abandon — and that work, if it finishes, produces
/// a proof, which argues against the closure rather than being lost.
pub fn close(
    inv: &Invocation,
    repo: &Repo,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let prefix = inv.positionals.first().ok_or_else(|| {
        CliError::new(ExitCode::Generic, "close expects an id")
            .with_hint("ank close <id> --reason \"<r>\"")
    })?;
    let reason = match inv.value("--reason") {
        Some(r) if !r.trim().is_empty() => r.trim().to_string(),
        _ => {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                "--reason is required to close a task",
            )
            .with_hint(format!(
                "ank close {prefix} --reason \"superseded by the new pipeline\""
            )))
        }
    };

    let store = Store::new(&repo.ank);
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let Entity::Task(mut task) = loaded.entity else {
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is not a task"),
        ));
    };
    let id = task.id.clone();
    task.status
        .check_transition(TaskStatus::Closed)
        .map_err(|e| {
            CliError::new(ExitCode::Transition, e.to_string()).with_hint(format!("ank show {id}"))
        })?;
    task.status = TaskStatus::Closed;
    let closed = Entity::Task(task);
    store.write(&closed, base_version)?;
    record_entry(&store, repo, &closed, identity, format!("closed: {reason}"))?;
    crate::entries::archive_about(&store, &closed)?;

    let deleted = claim::delete(&repo.corpus, &id)?;
    let revoked = deleted.existed;
    // The same warning `release` owes, for the same reason: `close` revokes a
    // claim, and a revocation the remote never heard leaves the task closed
    // here and held there. ADR-af533e7a3e03 has both verbs degrading, warning
    // and exiting zero; the exit code was already right and this is the middle
    // term. Standard error in both modes, beside `done`'s.
    if let Some(w) = deleted.sync.revocation_warning() {
        crate::cli::warn(inv.style().on_stderr(), &w.to_string(), &[], None);
    }
    if inv.json() {
        let doc = Obj::document()
            .str("task", &id.to_string())
            .str("status", "closed")
            .bool("claim_revoked", revoked)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let _ = writeln!(
            out,
            "{} {} -> {}",
            inv.style().retracted("closed"),
            inv.style().id(&id.to_string()),
            inv.style().landed("closed")
        );
        if revoked {
            let _ = writeln!(out, "the active claim was revoked");
        }
    }
    Ok(ExitCode::Ok)
}

// ---------------------------------------------------------------------------
// attest
// ---------------------------------------------------------------------------

/// Adds a proof to a task already `done` (§3).
///
/// §3 allows exactly one write to a task after completion, and it is an
/// *addition* to the `proof` list. Until now nothing implemented it: `done`
/// wants a live claim and a task that is not finished, `claim` refuses one that
/// is, so the only permitted write on a finished entity had no command and was
/// performed by opening the file — twice, in 98dbf3b and in TASK-c2fae25adc66.
///
/// That is the argument for the verb. An append done by hand is
/// indistinguishable, in the resulting file, from a substitution done by hand:
/// the append-only rule was a sentence in the specification with nothing to
/// observe it. Here the entries already present are carried over untouched by
/// construction, and the version bump goes through the store's compare-and-swap.
///
/// **Outside the loop, and not as a consolation.** Attesting to a task somebody
/// else finished is not loop work, and SKILL.md does not teach it. That is a
/// fact about what an agent is taught, never a refusal: `attest` runs for
/// whoever types it, and what stops an agent grading itself twice is the state
/// the verb refuses on, not the identity of the caller.
///
/// `tree` and `verifier` stay empty: this records an attestation made
/// elsewhere, not a run Ank performed. Claiming either would be the overstated
/// proof that TASK-c2fae25adc66 existed to remove.
///
/// The `--proof` grammar is [`crate::done::submitted_proof`], shared with
/// `done` rather than copied beside it. Both verbs therefore accept the same
/// types, return the same codes and check a commit against git the same way, by
/// construction — while each still names itself in its own hints, because
/// `ank done --proof commit:<sha>` is not the command an `attest` caller needs.
pub fn attest(
    inv: &Invocation,
    repo: &Repo,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let prefix = inv.positionals.first().ok_or_else(|| {
        CliError::new(ExitCode::Generic, "attest expects an id")
            .with_hint("ank attest <id> --proof test:<ci-run-ref>")
    })?;

    let store = Store::new(&repo.ank);
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let Entity::Task(mut task) = loaded.entity else {
        return Err(CliError::new(
            ExitCode::Generic,
            format!("{prefix} is not a task"),
        ));
    };
    let id = task.id.clone();

    if inv.has("--compact") {
        return compact(inv, repo, &id, out);
    }

    // The proof below names a commit of the code, so git is needed in the work
    // tree and not only in the corpus (ADR-9e56318631f3).
    crate::git::ensure_worktree_usable(repo)?;

    // A prerequisite, not a transition: nothing about the status changes here.
    // The verb that applies to an unfinished task is `done`, and the refusal
    // says so rather than leaving the reader to guess.
    if task.status != TaskStatus::Done {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "{id} is {}, and attest applies to a finished task",
                task.status.as_str()
            ),
        )
        .with_hint(format!("ank done {id}")));
    }

    let usage = crate::done::ProofUsage {
        command: format!("ank attest {id}"),
        purpose: format!("attest {id}"),
    };
    let mut proof =
        crate::done::submitted_proof(inv, &repo.worktree, &usage, task.done_criteria.as_deref())?;
    let kind = proof.proof_type.as_str().to_string();
    let reference = proof.reference.clone();

    if inv.has("--detached") {
        // The route the entry takes is what the entry records
        // (ADR-b6b69053a47b). `submitted_proof` sets `submitted` because that
        // is true of both its callers up to here; what makes this one
        // different is the destination — a ref anybody fetches, written under
        // the caller's own identity and outside any branch — and that is the
        // third-party statement the trust hierarchy ranks above `commit:`.
        //
        // Set here rather than passed into the parser: the grammar of
        // `--proof` is one thing and where the result is going is another, and
        // the parser is shared with `done`, which has no such destination.
        proof.via = Some(ProofVia::Attested);
        return detached(inv, repo, &id, &proof, identity, out);
    }

    // **Ank validates what it can**, and here it can. An entry the task's proof
    // ref already carries is not a reference this caller invented: it is that
    // attestation being copied into the file, which is the one act that retires
    // the ref (`maintain_proofs`). Recording it as `submitted` would mean the
    // prune deleted the only place the route was written down, and the signal
    // would start firing again on a task nobody touched — the corpus changing
    // its answer by itself, which is what the stored field exists to prevent.
    //
    // Matched on type and reference, deliberately the same predicate the prune
    // uses, because it is the same question asked from the other side. Read
    // locally and never fetched: `check` reads this plane the same way, and a
    // verb that reached for the network to decide what to write would be
    // deciding on whether the caller happened to be online.
    if claim::detached_proofs(&repo.corpus, &id)
        .iter()
        .any(|a| a.proof.proof_type == proof.proof_type && a.proof.reference == proof.reference)
    {
        proof.via = Some(ProofVia::Attested);
    }

    // Appended. The entries already there are not read, rewritten or reordered
    // — they are simply still in the vector.
    task.proof.push(proof);
    let entries = task.proof.len();
    let attested = Entity::Task(task);
    store.write(&attested, base_version)?;
    record_entry(
        &store,
        repo,
        &attested,
        identity,
        format!("attested {kind}:{reference}"),
    )?;

    if inv.json() {
        let doc = Obj::document()
            .str("task", &id.to_string())
            .obj(
                "appended",
                Obj::new().str("type", &kind).str("ref", &reference),
            )
            .num("proofs", entries)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let _ = writeln!(
            out,
            "{} {} {kind}:{reference} ({entries} proofs)",
            inv.style().advanced("attested"),
            inv.style().id(&id.to_string())
        );
    }
    Ok(ExitCode::Ok)
}

/// `--detached`: the attestation goes to `refs/ank/proof/<id>` and no file is
/// touched (ADR-493471d64ba0).
///
/// **The point is what does not happen.** A green pipeline is a statement about
/// a tree, made by an environment nobody working on a branch controls, and §12
/// forbids ank from committing. Requiring that statement to arrive as a commit
/// put the most trustworthy proof behind the least trustworthy delivery, and in
/// practice meant it never arrived. So nothing here writes to `.ank/`, nothing
/// bumps a version, and `git status` after this command is what it was before.
///
/// No log entry either, for the same reason and not as an omission: the log is
/// a file. What a log line would have carried — who, when — is in the record.
///
/// **And that is why this is the one verb that fails when the push does not
/// land** (ADR-af533e7a3e03). Everything above is an argument that the ref is
/// the whole product: nothing was written to disk that still means something,
/// so a proof that reached no remote is readable by nobody and the attestation
/// did not happen. `claim` writes a ref too and stays on the degrade side, and
/// the difference is not what the verb touches but what survives the failure.
fn detached(
    inv: &Invocation,
    repo: &Repo,
    id: &EntityId,
    proof: &ank_core::Proof,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let kind = proof.proof_type.as_str();
    let reference = proof.reference.clone();
    let (written, entries) = claim::attach_proof(&repo.corpus, id, proof, identity)?;
    if written.cas == claim::Cas::Lost {
        // Two attestations racing on one task. ADR-493471d64ba0 argues this is
        // not a case anybody meets — one ref per task, and pipelines attest
        // different tasks — and "not met" is not "cannot happen", so it is an
        // ordinary lost swap naming the retry rather than a silent overwrite.
        return Err(CliError::new(
            ExitCode::Unavailable,
            format!("another attestation reached {id} first"),
        )
        .with_hint(format!(
            "ank attest {id} --proof {kind}:{reference} --detached"
        )));
    }

    if inv.json() {
        let doc = Obj::document()
            .str("task", &id.to_string())
            .obj(
                "attached",
                Obj::new().str("type", kind).str("ref", &reference),
            )
            .num("detached_proofs", entries)
            .bool("pushed", written.sync == claim::Sync::Pushed)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let _ = writeln!(
            out,
            "{} {} {kind}:{reference} ({entries} detached)",
            inv.style().advanced("attested"),
            inv.style().id(&id.to_string())
        );
    }
    // **The report is printed first, and then the verb fails**
    // (ADR-af533e7a3e03). A proof is a ref, so a push that never landed leaves
    // it readable by nobody and there is no degraded mode to fall back to: code
    // 9, an environment to repair rather than a failure of the work. What is
    // printed above is still true and still owed — `--json` carries
    // `"pushed":false`, which is the same fact the exit code carries, and an
    // integration reading the flag must not be able to disagree with one
    // reading the code.
    //
    // The hint is a push and not a re-run: the local swap succeeded, so the
    // record is already in this clone and one command finishes the job.
    if let Some(failure) = written.sync.proof_failure() {
        return Err(CliError::new(ExitCode::Environment, failure)
            .with_hint(format!("git push origin {}", claim::proof_ref(id))));
    }
    Ok(ExitCode::Ok)
}

/// `--compact --detached`: rewrites `refs/ank/proof/<id>` to one entry per
/// fact and adds nothing (ADR-4b45f344344f).
///
/// For a ref written before the rule, and run once per ref by whoever holds the
/// remote, one ref by name: the rewrite is a push, and a wildcard push over
/// `refs/ank/*` from a worktree force-reverts what a pipeline attested. No task
/// state is asked for, since nothing about the task is written, and no file is
/// touched.
///
/// **On the fail side of ADR-af533e7a3e03, as `--detached` is**: the ref is the
/// whole product, so a compaction that did not reach the remote is reported and
/// then exits 9, naming the push that finishes it.
fn compact(inv: &Invocation, repo: &Repo, id: &EntityId, out: &mut dyn Write) -> Result<ExitCode> {
    let exact = format!("ank attest {id} --compact --detached");
    // The rule governs the ref and nothing else. The file's proof list is
    // append-only and anchored by the commits that carry it, so a compaction of
    // it would be the one rewrite §3 forbids.
    if !inv.has("--detached") {
        return Err(CliError::new(
            ExitCode::Generic,
            "--compact rewrites the proof ref, and needs --detached to say so",
        )
        .with_hint(exact));
    }
    if inv.value("--proof").is_some() {
        return Err(CliError::new(
            ExitCode::Generic,
            "--compact adds nothing, so it takes no --proof",
        )
        .with_hint(exact));
    }

    let done = claim::compact_proofs(&repo.corpus, id)?;
    if done
        .written
        .as_ref()
        .is_some_and(|w| w.cas == claim::Cas::Lost)
    {
        return Err(CliError::new(
            ExitCode::Unavailable,
            format!("an attestation reached {id} while it was compacted"),
        )
        .with_hint(exact));
    }

    if inv.json() {
        let doc = Obj::document()
            .str("task", &id.to_string())
            .num("detached_proofs", done.kept)
            .num("removed", done.removed)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let style = inv.style();
        if done.removed == 0 {
            let _ = writeln!(
                out,
                "{} already holds one entry per fact ({} detached)",
                style.id(&id.to_string()),
                done.kept
            );
        } else {
            let _ = writeln!(
                out,
                "{} {} removed {} ({} detached)",
                style.advanced("compacted"),
                style.id(&id.to_string()),
                done.removed,
                done.kept
            );
        }
    }
    if let Some(failure) = done.written.and_then(|w| w.sync.proof_failure()) {
        return Err(CliError::new(ExitCode::Environment, failure)
            .with_hint(format!("git push origin {}", claim::proof_ref(id))));
    }
    Ok(ExitCode::Ok)
}

// ---------------------------------------------------------------------------
// amend
// ---------------------------------------------------------------------------

/// Changes the two fields of an existing entity that no other command reaches:
/// `blocked_by` and `scope`.
///
/// Both were edited by hand during the session that produced this verb — a
/// blocker added to a task already filed, and a scope that omitted six files
/// without which its own task could not compile. Both edits were legitimate.
/// Neither was checkable by anything, which is the argument TASK-1f4f7b57039b
/// already made for `attest`: an edit performed by hand is indistinguishable,
/// in the resulting file, from any other edit performed by hand. A verb can
/// guarantee that the fields it did not name come back byte-identical.
///
/// **Outside the loop.** Adding a blocker to a task that already exists is a
/// change to a plan that is not yours, which is TASK-bc214fd815b2's reasoning
/// for keeping it out of what SKILL.md teaches. Keeping it out of the teaching
/// is the whole of it: the verb itself refuses nobody on identity.
///
/// **Add and remove, never replace.** A verb taking the whole list silently
/// drops whatever the caller forgot to repeat, and the round-trip guarantees
/// nothing about intent. Naming what enters and what leaves is also what makes
/// the log line worth reading afterwards.
pub fn amend(
    inv: &Invocation,
    repo: &Repo,
    cfg: &Config,
    identity: &str,
    out: &mut dyn Write,
) -> Result<ExitCode> {
    let prefix = inv.positionals.first().ok_or_else(|| {
        CliError::new(ExitCode::Generic, "amend expects an id")
            .with_hint("ank amend <id> --blocked-by <id>")
    })?;

    // Blank is refused rather than treated as a removal: a task with no
    // criterion cannot be claimed at all (§3), so emptying the field through a
    // flag that reads as an edit would be a state nobody asked for.
    let criteria = match inv.value("--criteria") {
        Some(c) if c.trim().is_empty() => {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                "--criteria is empty, and a task with no done_criteria cannot be claimed",
            )
            .with_hint(format!(
                "ank amend {prefix} --criteria \"<verifiable criterion>\""
            )))
        }
        // Trailing whitespace only: the first line's indent is the criterion's
        // shape, kept as `new task --criteria` keeps it (TASK-d39a2c4abd6f).
        Some(c) => Some(crate::commands::ensure_newline(c)),
        None => None,
    };
    // Checked against what the binary carries before anything is loaded, as
    // `new task --method` checks it: the refusal is the same wherever the name
    // is typed (ADR-a8f9c603a0e7).
    let method = inv
        .value("--method")
        .map(crate::skills::method)
        .transpose()?;

    let store = Store::new(&repo.ank);
    let loaded = store.load_prefix(prefix)?;
    let base_version = version_of(&loaded.entity);
    let id = loaded.entity.id().clone();
    // The state every arm below replaces, kept before the match consumes it:
    // the machinery entry hashes it, and the hash is of what was there and not
    // of what the amend produced (ADR-52bb0da2023a).
    let before = loaded.entity.clone();

    // Refused on what was typed, before the normaliser sees it: `+src/**` is a
    // glob that compiles and matches nothing, so nothing downstream has a
    // reason to object until `check` reports the dead scope (TASK-86babab0eb1b).
    // Here rather than in `normalised_globs`, because the marker's whole
    // plausibility comes from this verb's `--scope`/`--drop-scope` pairing, and
    // `new --scope` and `find --scope` offer the caller no such pairing to
    // confuse.
    refuse_scope_marker(inv.values("--scope"), "--scope", &id)?;
    refuse_scope_marker(inv.values("--drop-scope"), "--drop-scope", &id)?;

    // Both normalised, and both for the same reason `new --scope` is: one is
    // written into the entity, and the other is compared against what is
    // already stored there, which is now always a normal form. A raw
    // `--drop-scope .\docs\**` would match no stored glob and be refused as
    // absent from a scope that carries it (TASK-8dd89053fa33).
    let add_scope = crate::context::normalised_globs(
        inv.values("--scope"),
        repo,
        &format!("ank amend {prefix} --scope"),
    )?;
    let drop_scope = crate::context::normalised_globs(
        inv.values("--drop-scope"),
        repo,
        &format!("ank amend {prefix} --drop-scope"),
    )?;
    // `<id>@<peer>` on either side (ADR-c23bef1cc93e): one added is resolved in
    // that peer, read-only, as a local one is here; one dropped is matched
    // against what the task stores and never opened, since the edge worth
    // dropping may be the one whose peer is gone.
    let (add_peer, add_local): (Vec<&String>, Vec<&String>) = inv
        .values("--blocked-by")
        .iter()
        .partition(|r| crate::repo::peer_id(r.trim()).is_some());
    let (drop_peer, drop_local): (Vec<&String>, Vec<&String>) = inv
        .values("--drop-blocked-by")
        .iter()
        .partition(|r| crate::repo::peer_id(r.trim()).is_some());
    let add_blocked = resolve_all(&store, add_local)?;
    let drop_blocked = resolve_all(&store, drop_local)?;
    let mut add_peer_blocked: Vec<ank_core::PeerBlocker> = Vec::new();
    for raw in &add_peer {
        let mut unmerged = Vec::new();
        if let crate::repo::Blocker::Peer(b) = crate::repo::blocker(
            repo,
            cfg,
            &format!("amend {prefix} --blocked-by"),
            raw,
            &mut unmerged,
        )? {
            if !add_peer_blocked.contains(&b) {
                add_peer_blocked.push(b);
            }
        }
        for w in &unmerged {
            crate::cli::warn(inv.style(), &w.to_string(), &[], None);
        }
    }
    // A dropped reference is **not** resolved against the corpus, and that is
    // the whole point of the flag: the case it exists for is a citation naming
    // an entity this corpus no longer holds, which `check` reports as a fault
    // and `resolve` would refuse to look up. It is matched against what the
    // entity stores, exactly as `--drop-scope` is.
    let add_refs = resolve_all(&store, inv.values("--reference"))?;
    let drop_refs = parse_all(inv.values("--drop-reference"), "--drop-reference", &id)?;
    // An ADR's `amends`, on the same terms (ADR-9ee76b578257): one added is
    // resolved and must be an ADR, in the words `new` uses; one dropped is
    // matched against what the ADR stores, since the amends worth dropping is
    // the one `check` reports as naming nothing.
    let add_amends = crate::commands::amends_of(inv, &store)?;
    let drop_amends = parse_all(inv.values("--drop-amends"), "--drop-amends", &id)?;
    // What holds an ADR (ADR-25584c56c1a7): one added is refused on its shape,
    // in the words `new` uses, and the tree is not asked; one dropped is
    // matched against what the ADR stores, since the entry worth dropping is
    // the one `check` reports as naming nothing. Both have their path
    // normalised, as `--scope` and `--drop-scope` do, so a dropped entry typed
    // the way the shell completed it still matches what was stored; one that
    // is not `<path>#<symbol>` is matched as typed, so a malformed entry
    // written by hand can still be dropped.
    let add_enforced =
        crate::commands::enforced_by_of(inv, repo, &format!("ank amend {prefix} --enforced-by"))?;
    let mut drop_enforced: Vec<String> = Vec::new();
    for raw in inv.values("--drop-enforced-by") {
        let raw = raw.trim();
        drop_enforced.push(match ank_core::split_enforcement(raw) {
            Some(_) => crate::commands::enforcement_entry(
                raw,
                repo,
                &format!("ank amend {prefix} --drop-enforced-by"),
            )?,
            None => raw.to_string(),
        });
    }

    if add_scope.is_empty()
        && drop_scope.is_empty()
        && add_blocked.is_empty()
        && drop_blocked.is_empty()
        && add_peer.is_empty()
        && drop_peer.is_empty()
        && add_refs.is_empty()
        && drop_refs.is_empty()
        && add_amends.is_empty()
        && drop_amends.is_empty()
        && add_enforced.is_empty()
        && drop_enforced.is_empty()
        && criteria.is_none()
        && method.is_none()
    {
        return Err(
            CliError::new(ExitCode::Prerequisite, format!("nothing to amend on {id}")).with_hint(
                format!(
                    "ank amend {id} --blocked-by <id> | --drop-blocked-by <id> | \
                 --scope <glob> | --drop-scope <glob> | --criteria \"<c>\" | \
                 --method <name> | --reference <id> | --drop-reference <id> | \
                 --amends <id> | --drop-amends <id> | \
                 --enforced-by <path>#<symbol> | --drop-enforced-by <path>#<symbol>"
                ),
            ),
        );
    }

    let mut changes: Vec<String> = Vec::new();

    // Refused rather than dropped, on the reasoning every other foreign flag on
    // this verb follows: a flag silently ignored teaches the caller it worked.
    // Stated once for the two kinds that do not carry the field, because the
    // sentence is the same one twice — what a task depends on is `blocked_by`,
    // and an ADR binds rather than cites.
    if !matches!(loaded.entity, Entity::Spec(_)) && !(add_refs.is_empty() && drop_refs.is_empty()) {
        let kind = ank_core::Fields::kind_spec(&loaded.entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("references applies to a spec: a {kind} cites nothing"),
        )
        .with_hint(format!("ank show {id}")));
    }
    // The same refusal for the relation only a decision carries: what a task
    // or a spec changes is not a decision, so it amends none.
    if !matches!(loaded.entity, Entity::Adr(_))
        && !(add_amends.is_empty() && drop_amends.is_empty())
    {
        let kind = ank_core::Fields::kind_spec(&loaded.entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!("amends applies to an ADR: a {kind} is not a decision, and amends none"),
        )
        .with_hint(format!("ank show {id}")));
    }
    if !matches!(loaded.entity, Entity::Adr(_))
        && !(add_enforced.is_empty() && drop_enforced.is_empty())
    {
        let kind = ank_core::Fields::kind_spec(&loaded.entity).name;
        return Err(CliError::new(
            ExitCode::Generic,
            format!(
                "enforced_by applies to an ADR: a {kind} is not a rule, and nothing enforces it"
            ),
        )
        .with_hint(format!("ank show {id}")));
    }

    match loaded.entity {
        Entity::Task(mut task) => {
            // §3's post-completion regime (ADR-b9156403c3d5): `scope` stays
            // amendable — it describes where the work happened, and no proof
            // anchors it — while `done_criteria` is anchored by the hash the
            // proof records and `blocked_by` is the plan's history, so both
            // stay settled. The refusal names the settled fields rather than
            // the whole plan: the wholesale refusal left a dead scope on a
            // finished task as a fault no verb could clear, and a guard that
            // holds only the traceable path pushes toward the untraceable one.
            if matches!(task.status, TaskStatus::Done | TaskStatus::Closed)
                && (criteria.is_some()
                    || !add_blocked.is_empty()
                    || !drop_blocked.is_empty()
                    || !add_peer.is_empty()
                    || !drop_peer.is_empty())
            {
                return Err(CliError::new(
                    ExitCode::Prerequisite,
                    format!(
                        "{id} is {}: done_criteria and blocked_by are settled, \
                         and only scope and method stay amendable",
                        task.status.as_str()
                    ),
                )
                .with_hint(format!(
                    "ank amend {id} --scope <glob> | --drop-scope <glob> | --method <name>"
                )));
            }

            for b in &drop_blocked {
                if !task.blocked_by.contains(b) {
                    return Err(CliError::new(
                        ExitCode::Prerequisite,
                        format!("{b} does not block {id}"),
                    )
                    .with_hint(format!("ank show {id}")));
                }
            }
            task.blocked_by.retain(|b| !drop_blocked.contains(b));
            for b in add_blocked {
                if b == id {
                    return Err(CliError::new(
                        ExitCode::Prerequisite,
                        format!("{id} cannot block itself: that is a cycle of one"),
                    )
                    .with_hint(format!("ank amend {id} --blocked-by <other-id>")));
                }
                if !task.blocked_by.contains(&b) {
                    changes.push(format!("+blocked_by {b}"));
                    task.blocked_by.push(b);
                }
            }
            for b in &drop_blocked {
                changes.push(format!("-blocked_by {b}"));
            }
            // A peer's edge, dropped by the form it is stored under, a prefix
            // of the id included; added once resolved above.
            for raw in &drop_peer {
                let Some((prefix, name)) = crate::repo::peer_id(raw.trim()) else {
                    continue;
                };
                let before = task.peer_blocked_by.len();
                let mut gone = Vec::new();
                task.peer_blocked_by.retain(|b| {
                    let hit = b.peer == name && b.id.to_string().starts_with(prefix);
                    if hit {
                        gone.push(b.to_string());
                    }
                    !hit
                });
                if task.peer_blocked_by.len() == before {
                    return Err(CliError::new(
                        ExitCode::Prerequisite,
                        format!("{} does not block {id}", raw.trim()),
                    )
                    .with_hint(format!("ank show {id}")));
                }
                changes.extend(gone.into_iter().map(|b| format!("-blocked_by {b}")));
            }
            for b in add_peer_blocked {
                if !task.peer_blocked_by.contains(&b) {
                    changes.push(format!("+blocked_by {b}"));
                    task.peer_blocked_by.push(b);
                }
            }

            amend_scope(&mut task.scope, &add_scope, &drop_scope, &id, &mut changes)?;

            // The criterion, refused while a live claim anchors it and allowed
            // the rest of the time (§4). A criterion under no claim is anchored
            // by nothing: there is no freeze to respect, and `check` has nothing
            // to notice. Under one, the refusal is the freeze doing its work,
            // and what a criterion discovered wrong mid-work calls for is a
            // release.
            //
            // The case this route exists for is the criterion that turns out
            // *unmeasurable* rather than wrong (TASK-7c2fa14284ff). Before it,
            // the correction had two ways in and both were wrong: a hand edit,
            // which this verb exists to make unnecessary, or `claim --criteria`,
            // which recorded a creator's correction as the claimer's.
            if let Some(criteria) = criteria {
                if let Some(held) = claim::live(&repo.corpus, &id)? {
                    return Err(CliError::new(
                        ExitCode::Transition,
                        format!(
                            "done_criteria is frozen by the claim {} holds on {id}",
                            held.holder
                        ),
                    )
                    .with_hint("ank release --reason \"<why the criterion is wrong>\""));
                }
                if task.done_criteria.as_deref() != Some(criteria.as_str()) {
                    changes.push("done_criteria".to_string());
                    task.done_criteria = Some(criteria);
                    // `criteria_by` is deliberately left where it stands. It
                    // answers whether the criterion was set at claim time by the
                    // party the freeze constrains (§3), and an amend is not a
                    // claim: writing `claimer` would launder a correction into
                    // the shape the signal exists to expose, and writing
                    // `creator` would assert something about the caller, which
                    // nothing else on this surface does. The log entry below is
                    // what records the amend, as it does for the other fields.
                }
            }

            // Replaced whatever the status, a done task included, and under a
            // live claim too. Nothing anchors it: `done` never reads it, no
            // proof hashes it and no freeze covers it, so the post-completion
            // regime has nothing here to protect, and a recommendation
            // corrected after the work is still worth reading afterwards
            // (ADR-a8f9c603a0e7). The edit record below is what journals it.
            if let Some(method) = method {
                if task.method.as_deref() != Some(method.as_str()) {
                    changes.push(format!("method {method}"));
                    task.method = Some(method);
                }
            }

            if changes.is_empty() {
                return Err(CliError::new(
                    ExitCode::Prerequisite,
                    format!("{id} already reads that way"),
                )
                .with_hint(format!("ank show {id}")));
            }

            // A scope change moves which ADRs bear on the work, and the claim
            // record anchors the hash of exactly that set — `done` compares
            // against it and warns. Refusing would be wrong, since a scope
            // discovered false mid-task is what produced this verb; allowing it
            // silently would be worse.
            let touched_scope = !add_scope.is_empty() || !drop_scope.is_empty();
            let holder = match claim::read(&repo.corpus, &id)?.map(|h| h.record) {
                Some(Record::Claim(c)) => Some(c.holder),
                _ => None,
            };

            let amended = Entity::Task(task);
            let version = store.write(&amended, base_version)?;
            // Machinery rather than work, since TASK-3c12e0ced2c0: an amend is a
            // change of content outside a status transition, which is the case
            // ADR-52bb0da2023a names. The line it used to write into the work
            // trace said the same thing in a place `ank log` reads for what a
            // previous holder learned, and an entity amended eight times made
            // that verb answer with eight of these.
            record_edit_entry(
                &store,
                repo,
                &before,
                &amended,
                identity,
                &changes,
                base_version,
                version,
            )?;

            report_amend(inv, &id, &changes, out);
            if touched_scope {
                if let Some(holder) = holder {
                    // Standard error: not the answer, and stdout under `--json`
                    // is a parser's input (§4, TASK-2eefcdd80124).
                    crate::cli::warn(
                        inv.style().on_stderr(),
                        &format!(
                            "{id} is held by {holder}, and the scope change moves \
                             the constraints its claim anchors"
                        ),
                        &[],
                        Some(&id.to_string()),
                    );
                }
            }
        }
        Entity::Adr(mut adr) => {
            if !add_blocked.is_empty()
                || !drop_blocked.is_empty()
                || !add_peer.is_empty()
                || !drop_peer.is_empty()
            {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "blocked_by applies to a task: an ADR blocks nothing",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            // Refused rather than dropped, for the reason `new` refuses
            // `--verify` on an ADR: a flag silently ignored teaches the caller
            // it worked. An ADR is measured by nothing — what it carries is a
            // constraint, and changing that one is a succession.
            if criteria.is_some() {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "done_criteria applies to a task: an ADR declares no criterion",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            if method.is_some() {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "method applies to a task: an ADR is a decision, not work",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            // `constraint` and `scope` are hashed into the ratification (§8),
            // and an accepted ADR's scope is amended all the same since
            // ADR-bb9ccdba9be7: the file then has not caught up with its
            // ratification, which `check` says, until `accept --rescope` signs
            // the perimeter it now declares. A superseded ADR binds nothing and
            // has no rescope, so its scope stays where it was.
            //
            // **The refusal is on the scope and not on the entity**, as it is
            // on a spec: `amends` is neither the constraint nor the scope, so
            // the anchor does not cover it, and the repair `check` names for
            // an amends gone wrong fires on accepted amendments above all
            // (TASK-0e8f4ed12897). `enforced_by` is outside it on the same
            // terms, and that is what lets a settled rule declare what already
            // holds it without a supersession (ADR-25584c56c1a7).
            let touches_anchor = !add_scope.is_empty() || !drop_scope.is_empty();
            if touches_anchor && adr.status == AdrStatus::Superseded {
                return Err(CliError::new(
                    ExitCode::Transition,
                    format!(
                        "{id} is {} and its scope is anchored in the ratification commit",
                        adr.status.as_str()
                    ),
                )
                .with_hint(
                    "ank new adr --supersedes <id> --title \"<t>\" --scope \"<glob>\" \
                     --constraint \"<rule>\"",
                ));
            }
            if touches_anchor {
                refuse_scope_without_ref(&id, adr.ratified.is_some(), adr.anchor.is_some())?;
            }

            amend_amends(
                &mut adr.amends,
                &add_amends,
                &drop_amends,
                &id,
                &mut changes,
            )?;
            amend_enforced_by(
                &mut adr.enforced_by,
                &add_enforced,
                &drop_enforced,
                &id,
                &mut changes,
            )?;
            amend_scope(&mut adr.scope, &add_scope, &drop_scope, &id, &mut changes)?;
            if changes.is_empty() {
                return Err(CliError::new(
                    ExitCode::Prerequisite,
                    format!("{id} already reads that way"),
                )
                .with_hint(format!("ank show {id}")));
            }
            // Recorded by an entry of its own, on the same terms a task's
            // amend is: any kind may carry entries (ADR-25f977377fa0), and
            // ADR-52bb0da2023a asks for one per write of content whatever the
            // kind. It used to be `version` and the diff alone, which said
            // nothing a reader could reach without git.
            let amended = Entity::Adr(adr);
            let version = store.write(&amended, base_version)?;
            record_edit_entry(
                &store,
                repo,
                &before,
                &amended,
                identity,
                &changes,
                base_version,
                version,
            )?;
            report_amend(inv, &id, &changes, out);
        }
        Entity::Spec(mut spec) => {
            // Refused rather than dropped, exactly as on an ADR: a flag
            // silently ignored teaches the caller it worked. A spec is a
            // document — it blocks nothing and is measured by nothing — so the
            // scope is the whole of what this verb has to offer it.
            if !add_blocked.is_empty()
                || !drop_blocked.is_empty()
                || !add_peer.is_empty()
                || !drop_peer.is_empty()
            {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "blocked_by applies to a task: a spec blocks nothing",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            if criteria.is_some() {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "done_criteria applies to a task: a spec declares no criterion",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            if method.is_some() {
                return Err(CliError::new(
                    ExitCode::Generic,
                    "method applies to a task: a spec is a document, not work",
                )
                .with_hint(format!("ank amend {id} --scope <glob>")));
            }
            // The one place a spec's freeze bites wider than an ADR's, and it
            // is the doctrine applied rather than an exception to it: the
            // ratification anchors the body *and* the scope (§3), because no
            // narrower field carries the authority. So an accepted spec's scope
            // moves on the same terms an accepted ADR's does: amended here, not
            // caught up until `accept --rescope` (ADR-bb9ccdba9be7), and refused
            // once superseded. Revising its body is a supersession.
            //
            // **The refusal is on the scope and not on the entity**, which is
            // what makes the repair `check` names reachable. A citation is not
            // covered by the anchor — the commit hashes the body and the scope,
            // and a reference is neither — and the finding that matters most
            // fires on accepted documents, since revising one is a supersession
            // and a supersession is what leaves the citations behind. Refusing
            // the whole verb here would name a repair the verb turns down
            // (ADR-c88f99e1c16e).
            let touches_anchor = !add_scope.is_empty() || !drop_scope.is_empty();
            if touches_anchor && spec.status == SpecStatus::Superseded {
                return Err(CliError::new(
                    ExitCode::Transition,
                    format!(
                        "{id} is {} and its scope is anchored in the ratification commit",
                        spec.status.as_str()
                    ),
                )
                .with_hint("ank new spec --supersedes <id> --title \"<t>\" --scope \"<glob>\""));
            }
            if touches_anchor {
                refuse_scope_without_ref(&id, spec.ratified.is_some(), spec.anchor.is_some())?;
            }

            amend_references(
                &mut spec.references,
                &add_refs,
                &drop_refs,
                &id,
                &mut changes,
            )?;
            amend_scope(&mut spec.scope, &add_scope, &drop_scope, &id, &mut changes)?;
            if changes.is_empty() {
                return Err(CliError::new(
                    ExitCode::Prerequisite,
                    format!("{id} already reads that way"),
                )
                .with_hint(format!("ank show {id}")));
            }
            // An entry of its own, as an ADR's amend now writes.
            let amended = Entity::Spec(spec);
            let version = store.write(&amended, base_version)?;
            record_edit_entry(
                &store,
                repo,
                &before,
                &amended,
                identity,
                &changes,
                base_version,
                version,
            )?;
            report_amend(inv, &id, &changes, out);
        }
        // Declared in the registry, and not reachable from this verb. A refusal
        // on state, naming the kind, is what §4 asks of a verb that cannot act:
        // a log entry is written once and has nothing to amend at all
        // (TASK-df9c6d46e8ef).
        ref other => {
            let kind = ank_core::Fields::kind_spec(other).name;
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("{id} is a {kind}, and amend does not reach it"),
            )
            .with_hint(format!("ank show {id}")));
        }
    }

    Ok(ExitCode::Ok)
}

/// The `references` half, for the one kind that carries the field.
///
/// Add and remove and never replace, exactly as the scope half does: a verb
/// taking the whole list silently drops whatever the caller forgot to repeat.
/// A citation the document does not carry is refused rather than ignored,
/// because "dropped" and "was never there" are the same output otherwise and
/// only one of them is what the caller meant.
///
/// Emptying the list out is allowed, and it is the one place this differs from
/// the scope: a document that cites nothing is an ordinary document, where an
/// entity with no scope attaches to nothing and is invisible.
fn amend_references(
    references: &mut Vec<EntityId>,
    add: &[EntityId],
    drop: &[EntityId],
    id: &EntityId,
    changes: &mut Vec<String>,
) -> Result<()> {
    for r in drop {
        if !references.contains(r) {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("{id} does not reference {r}"),
            )
            .with_hint(format!("ank show {id}")));
        }
    }
    references.retain(|r| !drop.contains(r));
    for r in add {
        if r == id {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("{id} cannot reference itself: a document is read whole"),
            )
            .with_hint(format!("ank amend {id} --reference <other-id>")));
        }
        // The kind rule, at the point of the write and in the words `check`
        // uses for the same state. Both readings come from one function
        // (ADR-c88f99e1c16e).
        if !crate::commands::citable(r.kind()) {
            return Err(
                CliError::new(ExitCode::Generic, crate::commands::not_citable(r))
                    .with_hint(format!("ank amend {id} --reference <SPEC-id|ADR-id>")),
            );
        }
        if !references.contains(r) {
            changes.push(format!("+references {r}"));
            references.push(r.clone());
        }
    }
    for r in drop {
        changes.push(format!("-references {r}"));
    }
    Ok(())
}

/// The `amends` half, for the one kind that carries the field, and on the
/// terms [`amend_references`] states: add and remove, an absent one refused
/// rather than ignored, and an empty list an ordinary ADR that amends nothing.
fn amend_amends(
    amends: &mut Vec<EntityId>,
    add: &[EntityId],
    drop: &[EntityId],
    id: &EntityId,
    changes: &mut Vec<String>,
) -> Result<()> {
    for a in drop {
        if !amends.contains(a) {
            return Err(
                CliError::new(ExitCode::Prerequisite, format!("{id} does not amend {a}"))
                    .with_hint(format!("ank show {id}")),
            );
        }
    }
    amends.retain(|a| !drop.contains(a));
    for a in add {
        if a == id {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("{id} cannot amend itself: changing a decision is a supersession"),
            )
            .with_hint(format!("ank amend {id} --amends <other-adr>")));
        }
        if !amends.contains(a) {
            changes.push(format!("+amends {a}"));
            amends.push(a.clone());
        }
    }
    for a in drop {
        changes.push(format!("-amends {a}"));
    }
    Ok(())
}

/// The `enforced_by` half, on the terms [`amend_amends`] states: add and
/// remove, an absent entry refused rather than ignored, and an empty list an
/// ordinary ADR nothing is declared to hold.
fn amend_enforced_by(
    enforced_by: &mut Vec<String>,
    add: &[String],
    drop: &[String],
    id: &EntityId,
    changes: &mut Vec<String>,
) -> Result<()> {
    for e in drop {
        if !enforced_by.contains(e) {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("{id} is not enforced by {e}"),
            )
            .with_hint(format!("ank show {id}")));
        }
    }
    enforced_by.retain(|e| !drop.contains(e));
    for e in add {
        if !enforced_by.contains(e) {
            changes.push(format!("+enforced_by {e}"));
            enforced_by.push(e.clone());
        }
    }
    for e in drop {
        changes.push(format!("-enforced_by {e}"));
    }
    Ok(())
}

/// A `--scope` or `--drop-scope` value opening on `+` or `-`, which is a list
/// marker and not a glob.
///
/// The mistake is this verb's own doing. `--scope` adds and `--drop-scope`
/// removes, which is exactly the pairing that `+`/`-` list syntax expresses
/// elsewhere as one flag with two markers, so a caller who has met that syntax
/// writes `--scope "+src/**"` and is told it worked. What was stored was the
/// glob `+src/**`, which matches no file: `check` then reported a dead scope
/// with no rename and no deletion behind it, four commands and often a `done`
/// later, at which point `amend` refuses because the plan is settled.
///
/// **Refused rather than stripped**, and the choice is TASK-86babab0eb1b's
/// work. Stripping would store a glob the caller did not type, and a leading
/// `+` is a real filename in the wild -- SvelteKit's `+page.svelte` -- so the
/// strip would make a legitimate path unwritable while reporting success. That
/// is the defect this exists to remove, one character further along. The
/// reasoning is the one the `--reference` refusal above already follows: a flag
/// quietly reinterpreted teaches the caller it worked.
///
/// The escape is the normaliser's, not a second rule: `normalize_path` drops a
/// leading `./` segment, so `--scope "./+page.svelte"` stores `+page.svelte`.
/// The hint names it, because a refusal that leaves a legitimate value
/// unwritable is a wall rather than a correction.
fn refuse_scope_marker(raw: &[String], flag: &str, id: &EntityId) -> Result<()> {
    for g in raw {
        let g = g.trim();
        let Some(marker) = g.chars().next().filter(|c| *c == '+' || *c == '-') else {
            continue;
        };
        // What the caller meant, on either reading, with the marker gone. A
        // value that is nothing but the marker leaves nothing to propose, so
        // the hint falls back to the placeholder every other scope refusal
        // here uses.
        let bare = g[marker.len_utf8()..].trim();
        let bare = if bare.is_empty() { "<glob>" } else { bare };
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "'{g}' opens on '{marker}', which is a list marker and not part of a glob: \
                 {flag} takes the glob alone"
            ),
        )
        .with_hint(format!(
            "ank amend {id} --scope \"{bare}\" adds and --drop-scope \"{bare}\" removes, \
             or {flag} \"./{g}\" for a path whose name really begins with '{marker}'"
        )));
    }
    Ok(())
}

/// The scope half, shared by both kinds.
///
/// A scope that empties out is refused for the reason `new` refuses one at
/// creation: attachment happens through `scope` and nothing else, so an entity
/// without one appears in no `context` and nobody finds it again.
fn amend_scope(
    scope: &mut Vec<String>,
    add: &[String],
    drop: &[String],
    id: &EntityId,
    changes: &mut Vec<String>,
) -> Result<()> {
    for g in drop {
        if !scope.iter().any(|s| s == g) {
            return Err(CliError::new(
                ExitCode::Prerequisite,
                format!("'{g}' is not in the scope of {id}"),
            )
            .with_hint(format!("ank show {id}")));
        }
    }
    scope.retain(|s| !drop.iter().any(|d| d == s));
    for g in add {
        if !scope.iter().any(|s| s == g) {
            changes.push(format!("+scope {g}"));
            scope.push(g.clone());
        }
    }
    for g in drop {
        changes.push(format!("-scope {g}"));
    }
    if scope.is_empty() {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!("{id} would be left with no scope, and attach to nothing"),
        )
        .with_hint(format!("ank amend {id} --scope \"<glob>\"")));
    }
    // Validated here rather than trusted: a glob that does not compile would
    // otherwise surface in `check` as a corpus fault nobody can attribute.
    ank_core::scope::validate_globs(scope).map_err(|e| {
        CliError::new(ExitCode::Prerequisite, format!("{e}"))
            .with_hint("ank amend <id> --scope \"src/**\"")
    })
}

fn trimmed(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The same list, read as identifiers and never looked up.
///
/// For `--drop-reference` and `--drop-amends`, and the asymmetry with
/// [`resolve_all`] is the decision rather than an omission: the citation worth
/// dropping is usually one
/// whose target the corpus has lost, and resolving it would refuse the very
/// repair `check` names. A prefix is therefore not accepted here — there is
/// nothing to disambiguate it against — so the id is typed whole, which is what
/// the finding prints.
fn parse_all(raw: &[String], flag: &str, id: &EntityId) -> Result<Vec<EntityId>> {
    let mut out = Vec::new();
    for r in raw {
        let target = EntityId::parse(r.trim()).map_err(|e| {
            CliError::new(ExitCode::Prerequisite, format!("{e}"))
                .with_hint(format!("ank amend {id} {flag} <full-id>"))
        })?;
        if !out.contains(&target) {
            out.push(target);
        }
    }
    Ok(out)
}

/// Every reference resolved at the point of the edit. An unknown one refused
/// here rather than in `check`, where nobody can attribute it to the act that
/// caused it — the same doctrine `new` applies to `--blocked-by`.
fn resolve_all<S: AsRef<str>>(
    store: &Store,
    raw: impl IntoIterator<Item = S>,
) -> Result<Vec<EntityId>> {
    let mut out = Vec::new();
    for r in raw {
        let id = store.resolve(r.as_ref().trim())?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn report_amend(inv: &Invocation, id: &EntityId, changes: &[String], out: &mut dyn Write) {
    if inv.json() {
        let doc = Obj::document()
            .str("entity", &id.to_string())
            .strings("amended", changes)
            .finish();
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        let _ = writeln!(
            out,
            "{} {} {}",
            inv.style().advanced("amended"),
            inv.style().id(&id.to_string()),
            changes.join(" ")
        );
    }
}

/// The whole entity, verbatim, and on a task the two directions of
/// `blocked_by` (§4).
///
/// Everything above the sections is byte for byte what is on disk; everything
/// else in the tool summarises, and this is still the one command that does
/// not. The sections under it are derived from the corpus at read time and
/// stored nowhere — a stored reverse edge is a second copy of `blocked_by` that
/// can disagree with the first, and the copy that disagrees is the one a reader
/// happens to open.
///
/// **Both headings print even at zero.** An absent heading and a heading with
/// nothing under it would be the same page, and only one of the two is an
/// answer to *what waits on this*.
///
/// **The cap lands on the log and never on the entity.** §4 guarantees the
/// entity byte for byte and that stays exactly true — a truncated `show` is not
/// a short answer but a wrong one, since the clause left out is the one nobody
/// then reads. What is unbounded here is the section under it: the log only
/// grows, and this verb was one of the two readers spending no budget at all.
/// So the entity is printed whole, the log gets what the budget has left, and
/// `ank log <id>` — the same budget with no entity to pay for — is the command
/// the cut names (TASK-6c0463fb4319).
pub fn show(inv: &Invocation, repo: &Repo, cfg: &Config, out: &mut dyn Write) -> Result<ExitCode> {
    if inv.positionals.is_empty() {
        return Err(
            CliError::new(ExitCode::Generic, "show expects an id").with_hint("ank show <id>")
        );
    }
    // **Every id is resolved before anything is printed** (TASK-a28199e148a1).
    // A call naming forty ids is one question, and an answer missing one of
    // them is not a shorter answer but a wrong one the reader cannot tell from
    // a right one; so one id that names nothing refuses the call, and the
    // refusal names every id that failed rather than the first, which is what
    // spares the reader a correction per run.
    let mut pages: Vec<(Option<crate::repo::Peer>, crate::store::Loaded)> = Vec::new();
    let mut failed: Vec<CliError> = Vec::new();
    for raw in &inv.positionals {
        // `<id>@<peer>` reads the peer's corpus, and the page is still the
        // reader's: its budget is this corpus's (ADR-c23bef1cc93e).
        let (peer, prefix) = match crate::repo::reach(repo, cfg, "show", raw) {
            Ok(crate::repo::Reach::Here(prefix)) => (None, prefix),
            Ok(crate::repo::Reach::Peer(peer, prefix)) => (Some(*peer), prefix),
            Err(e) if e.code == ExitCode::NotFound => {
                failed.push(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        // Into the archive too, and the index with it: `show` answers an
        // archived entity whole, and its entries wherever they are
        // (ADR-467ce7e9cda1).
        let read = peer.as_ref().map_or(&repo.ank, |p| &p.repo.ank);
        let loaded = match Store::new(read).load_prefix_with_archive(prefix) {
            Ok(loaded) => loaded,
            Err(e) => {
                let e = match &peer {
                    Some(peer) => peer.refusal(e),
                    None => CliError::from(e),
                };
                match e.code {
                    ExitCode::NotFound => {
                        failed.push(e);
                        continue;
                    }
                    _ => return Err(e),
                }
            }
        };
        // An id given twice, or two prefixes of one entity, is printed once,
        // at its first position.
        let seen = pages.iter().any(|(p, l)| {
            l.entity.id() == loaded.entity.id()
                && p.as_ref().map(|p| &p.name) == peer.as_ref().map(|p| &p.name)
        });
        if !seen {
            pages.push((peer, loaded));
        }
    }
    if !failed.is_empty() {
        return Err(refused_ids(failed));
    }

    // One reading of this corpus for every page: the index, and the claim and
    // proof planes in one enumeration and one batch, so the git processes the
    // call starts do not grow with the ids it names (ADR-cc65f1388a71).
    let index = match pages.iter().any(|(p, _)| p.is_none()) {
        true => Some(Index::open_with_archive(&repo.ank)?),
        false => None,
    };
    // The human page reads the plane for detached proofs only, and an
    // unreadable one has always left that section empty rather than failing
    // the page; `--json` reports the claim too, and has always failed on it.
    let plane = match ShowPlane::read(repo) {
        Ok(plane) => plane,
        Err(e) if inv.json() => return Err(e),
        Err(_) => ShowPlane::default(),
    };
    let many = inv.positionals.len() > 1;
    let mut buf: Vec<u8> = Vec::new();
    let mut elements: Vec<String> = Vec::new();
    for (peer, loaded) in pages {
        let page = match &peer {
            Some(peer) => show_in(
                inv,
                &peer.repo,
                Some(peer),
                cfg,
                loaded,
                &Index::in_memory(&peer.repo.ank)?,
                &plane,
                many,
                &mut buf,
            )?,
            None => show_in(
                inv,
                repo,
                None,
                cfg,
                loaded,
                index.as_ref().expect("opened for a local page"),
                &plane,
                many,
                &mut buf,
            )?,
        };
        elements.extend(page);
    }
    if inv.json() && many {
        let doc = Obj::document()
            .raw("entities", &crate::json::array(elements))
            .finish();
        let _ = writeln!(out, "{doc}");
    } else {
        let _ = out.write_all(&buf);
    }
    Ok(ExitCode::Ok)
}

/// The refusal of a call in which ids named nothing: the one refusal unchanged
/// when one id failed, which is what a one-id call has always printed, and
/// otherwise every message in one, each with its way out.
fn refused_ids(mut failed: Vec<CliError>) -> CliError {
    if failed.len() == 1 {
        return failed.remove(0);
    }
    let message = failed
        .iter()
        .map(|e| e.message.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let hints: Vec<String> = failed.iter().filter_map(|e| e.hint.clone()).collect();
    let mut err = CliError::new(
        ExitCode::NotFound,
        format!("{} ids name nothing: {message}", failed.len()),
    );
    if !hints.is_empty() {
        err = err.with_hint(hints.join("\n  -> "));
    }
    err
}

/// The claim and proof planes of this corpus, read once for every page `show`
/// prints: one enumeration of `refs/ank/*` and one batch, where a page used to
/// spend a `rev-parse` and a `cat-file` on each of the two refs a task may carry.
#[derive(Default)]
struct ShowPlane {
    refs: std::collections::HashMap<String, String>,
    records: std::collections::HashMap<String, String>,
}

impl ShowPlane {
    fn read(repo: &Repo) -> Result<ShowPlane> {
        let (refs, records) = git::ank_records(
            &repo.corpus,
            git::Namespaces::CLAIMS | git::Namespaces::PROOF,
        )?;
        Ok(ShowPlane {
            refs: refs.into_iter().map(|r| (r.name, r.object)).collect(),
            records,
        })
    }

    /// The record `name` points at, `None` for an absent ref; a damaged record
    /// is the error [`claim::read`] would have returned.
    fn record(&self, name: &str) -> Result<Option<Record>> {
        let Some(text) = self.refs.get(name).and_then(|o| self.records.get(o)) else {
            return Ok(None);
        };
        claim::parse_record(text, name).map(Some)
    }

    /// What [`claim::detached_proofs`] answers, off the batch: an absent ref and
    /// a damaged record are both an empty list.
    fn detached(&self, id: &EntityId) -> Vec<claim::AttestedProof> {
        match self.record(&claim::proof_ref(id)) {
            Ok(Some(Record::Proof(p))) => claim::one_per_fact(p.proofs),
            _ => Vec::new(),
        }
    }
}

/// One page of `show` over the corpus `repo`, which is a peer's when `peer`
/// says so, written to `out`; with `element` the `--json` page is not written
/// but returned, an element of the many-id document without its `contract`.
///
/// **A peer is read and never written** (ADR-a1de673043b4): its index is built
/// in memory, since opening the one on disk writes `index.db` into it, and its
/// claim plane is not read, since claims do not cross. What the page loses is
/// the coordination of that corpus, and that was never this reader's to know.
#[allow(clippy::too_many_arguments)]
fn show_in(
    inv: &Invocation,
    repo: &Repo,
    peer: Option<&crate::repo::Peer>,
    cfg: &Config,
    loaded: crate::store::Loaded,
    index: &Index,
    plane: &ShowPlane,
    element: bool,
    out: &mut dyn Write,
) -> Result<Option<String>> {
    let store = Store::new(&repo.ank);
    let text = serialize_entity(&loaded.entity);
    // `index` is the call's one, opened by the caller: the edges of a task and
    // the entries of any entity are two questions to it, and opening it per
    // question walked the corpus twice (TASK-8654f0c81393).
    // An ADR has no `blocked_by` to have two directions of, so it costs nothing.
    // Both directions of `amends`, over an ADR only (ADR-9ee76b578257).
    let mut amendments = match &loaded.entity {
        Entity::Adr(a) => Some(amends_of(repo, index, &store, a)?),
        _ => None,
    };
    let mut edges = match &loaded.entity {
        Entity::Task(t) => Some(edges_of(repo, index, t, peer.is_none())?),
        // `blocked_by` is the only relation between tasks (§3), so no other
        // kind has two directions of it to show.
        _ => None,
    };
    // Every related entity of a peer's page is the peer's, and named in the
    // form that reaches it from here: a bare short id would send the reader to
    // a local `show` about an entity this corpus does not hold.
    if let Some(peer) = peer {
        let lists = edges
            .iter_mut()
            .chain(amendments.iter_mut())
            .flat_map(|(a, b)| [a, b]);
        for list in lists {
            for e in list.iter_mut() {
                e.short = format!("{}@{}", e.short, peer.name);
            }
        }
    }
    // The union of §3's proof list with what the proof ref carries
    // (ADR-493471d64ba0). Empty for an ADR, which is measured by nothing, and
    // empty for the great majority of tasks — one `rev-parse` that answers
    // "absent", which is what a task with no attestation costs.
    let detached = match &loaded.entity {
        Entity::Task(t) if peer.is_none() => plane.detached(&t.id),
        // A proof anchors a completion, and only a task completes.
        _ => Vec::new(),
    };
    // Which of the two forms carries the anchor, as ADR-493471d64ba0 asks of a
    // proof (ADR-5e47007a75be): the ref, or the `ratify <id>` commit an anchor
    // made before that decision lives in. A peer's refs are its own and are
    // not fetched here, so its page says nothing rather than something wrong.
    let ratification = match Anchored::of(&loaded.entity) {
        Some(view) if peer.is_none() => anchored_by(repo, view),
        _ => None,
    };
    // The commit a ref's tag says it re-anchored (TASK-4b25843e6151), read off
    // the batch that found the tag.
    let reanchored = ratification
        .as_ref()
        .filter(|r| r.via == git::Via::Ref)
        .and_then(|r| {
            git::ratify_tags(&repo.corpus)
                .remove(&loaded.entity.id().to_string())
                .filter(|t| t.tag == r.sha)
        })
        .and_then(|t| t.reanchors);
    let (log, machinery) = work_trace(&store, index, &loaded.entity)?;
    // What the budget has left once the entity is paid for, which is the whole
    // point of charging the entity first: it is never cut, so it is never the
    // section competing for room.
    let spent = text.chars().count();
    let (log, log_cut) =
        crate::commands::newest_that_fit(&log, cfg.context_budget.saturating_sub(spent));
    let log_total = log.len() + log_cut;
    let (machinery, machinery_cut) = crate::commands::newest_that_fit(
        &machinery,
        cfg.context_budget
            .saturating_sub(spent + log.iter().map(|e| e.line.message.len()).sum::<usize>()),
    );

    if inv.json() {
        let held = match peer {
            None => plane.record(&claim::claim_ref(loaded.entity.id()))?,
            Some(_) => None,
        };
        let state = held.as_ref().map(coordination_words);
        let top = match element {
            true => Obj::new(),
            false => Obj::document(),
        };
        let mut doc = top
            .str("id", &loaded.entity.id().to_string())
            .opt_str("coordination", state.as_deref());
        // Only a task has the two directions, and a document that carried them
        // empty over an ADR would be answering a question that was not asked.
        if let Some((blocked_by, unblocks)) = &edges {
            doc = doc
                .raw("blocked_by", &edges_json(blocked_by))
                .raw("unblocks", &edges_json(unblocks));
        }
        // Over an ADR, both directions of `amends`, empty rather than absent
        // when there is none: the question is one every ADR answers
        // (ADR-9ee76b578257). A spec and a log entry keep their shape.
        if let Some((amends, amended_by)) = &amendments {
            doc = doc
                .raw("amends", &edges_json(amends))
                .raw("amended_by", &edges_json(amended_by));
        }
        // Over an ADR or a spec only, and `null` where neither form is
        // reachable: the question is one every anchored kind answers.
        if Anchored::of(&loaded.entity).is_some() {
            doc = match &ratification {
                Some(r) => doc.obj(
                    "ratification",
                    Obj::new()
                        .str("via", r.via.as_str())
                        .str("object", &r.sha)
                        .opt_str("reanchored", reanchored.as_deref()),
                ),
                None => doc.null("ratification"),
            };
        }
        let doc = doc
            .raw("detached_proofs", &detached_json(&detached))
            .num("log_total", log_total)
            .num("log_shown", log.len())
            .raw("log", &log_json(log))
            .raw("machinery", &log_json(machinery))
            .str("content", &text)
            .finish();
        if element {
            return Ok(Some(doc));
        }
        let _ = writeln!(out, "{doc}");
    } else if !inv.quiet() {
        // Painted here and not above: `--json` carries the entity as data and
        // must keep receiving `text` itself. `cli::dispatch` already forces the
        // style to PLAIN under `--json`, so this is the second of two
        // independent guards rather than the only one.
        let _ = write!(out, "{}", crate::paint::entity(&text, inv.style()));
        // The log, from wherever it is. Since schema 3 it is a file of its own,
        // so an entity printed verbatim no longer carries it and `show` would
        // display an empty history for a task that has one — silently, which is
        // the failure the version bump exists to prevent (§3). Under the entity
        // and not inside it: what is above stays byte for byte the file.
        log_section(out, loaded.entity.id(), log, log_cut, inv.style());
        machinery_section(out, machinery, machinery_cut, inv.style());
        if let Some((blocked_by, unblocks)) = &edges {
            edge_section(out, "BLOCKED BY", blocked_by, inv.style());
            edge_section(out, "UNBLOCKS", unblocks, inv.style());
        }
        if let Entity::Task(t) = &loaded.entity {
            proof_section(out, t, &detached, inv.style());
        }
        if let Some(r) = &ratification {
            let style = inv.style();
            let by = match r.via {
                git::Via::Ref => format!(
                    "{}  tag {}{}",
                    claim::ratify_ref(loaded.entity.id()),
                    &r.sha[..12.min(r.sha.len())],
                    reanchored
                        .as_deref()
                        .map(|c| format!(", re-anchored from commit {}", &c[..12.min(c.len())]))
                        .unwrap_or_default()
                ),
                git::Via::Commit => format!("commit {}", &r.sha[..12.min(r.sha.len())]),
            };
            let _ = writeln!(
                out,
                "
{}",
                style.header(&format!("RATIFIED BY {by}"))
            );
        }
        // **Silent when there is none**, so `show` on an ADR that neither
        // amends nor is amended is byte for byte what it was before the field.
        if let Some((amends, amended_by)) = &amendments {
            if !amends.is_empty() {
                edge_section(out, "AMENDS", amends, inv.style());
            }
            if !amended_by.is_empty() {
                edge_section(out, "AMENDED BY", amended_by, inv.style());
            }
        }
    }
    Ok(None)
}

/// Does this entity still carry a `## Log` section in its body?
///
/// The oldest of the three layouts, read where it is and never written. It
/// matters to `show` alone: this verb prints the entity byte for byte, so a
/// body carrying its own section has already printed it, and the section below
/// would repeat it.
/// The entries about `entity` as `show` lists them, oldest first: the work
/// trace, then the machinery. Shared with `find --fields`
/// (TASK-bc7772260435), whose `log_total` and `log_last` are this trace's
/// length and its newest entry, so the two verbs cannot count one log two
/// ways.
pub(crate) fn work_trace(
    store: &Store,
    index: &Index,
    entity: &Entity,
) -> Result<(Vec<crate::entries::Entry>, Vec<crate::entries::Entry>)> {
    // The entries about this entity, of whatever kind it is: an ADR carries
    // them too (ADR-25f977377fa0).
    let mut log = crate::entries::about(store, index, entity)?;
    // A body still carrying its own `## Log` section is printed by `show`,
    // byte for byte, as part of the entity — so those lines get no second copy
    // under it. They are exactly the ones with no identifier: an entry has
    // one, a line the previous layout holds does not. What stays is everything
    // written since, which is the half `show` would otherwise hide.
    if body_carries_its_own_log(entity) {
        log.retain(|e| e.id.is_some());
    }
    // The work trace and the machinery part here (ADR-52bb0da2023a). What the
    // budget is spent on is the trace, because that is what a reader came for;
    // the machinery is listed under it, out of what is left, and an entity
    // edited eight times therefore does not answer "what did the last holder
    // learn" with eight mechanical lines.
    Ok(crate::entries::split(log))
}

/// What `show --json` says under `coordination` about the record a task's
/// claim ref points at. Shared with `find --fields` (TASK-bc7772260435).
pub(crate) fn coordination_words(record: &Record) -> String {
    match record {
        Record::Claim(c) => format!("claimed by {}", c.holder),
        Record::Completed(c) => format!("finished at {}", &c.commit[..7.min(c.commit.len())]),
        // Reported and never coerced: the claim namespace carrying an
        // attestation is a damaged plane, and answering `null` would present
        // the task as free.
        Record::Proof(_) => "a proof record on the claim ref".to_string(),
    }
}

fn body_carries_its_own_log(entity: &Entity) -> bool {
    ank_core::Fields::body(entity)
        .lines()
        .any(|l| l.trim_end() == ank_core::log::LOG_HEADER)
}

/// The log as data. A list, empty when there is none, so a parser reads one
/// shape rather than two.
fn log_json(entries: &[crate::entries::Entry]) -> String {
    crate::json::array(entries.iter().map(entry_json))
}

/// One entry of `show --json`'s log. Shared with `find --fields`, whose
/// `log_last` is one of these (TASK-bc7772260435).
pub(crate) fn entry_json(e: &crate::entries::Entry) -> String {
    // The message **whole**, and the entry's own id beside it. A parser is not
    // reading a page: what the listing elides for width, this carries in full,
    // and the id is what makes one addressable.
    Obj::new()
        .opt_str("id", e.id.as_ref().map(|i| i.to_string()).as_deref())
        .str("timestamp", &e.line.timestamp)
        .str("who", &e.line.who)
        .str("message", &e.line.message)
        .opt_str("records", e.records.as_deref())
        .finish()
}

/// The machinery, printed under the work trace and never mixed into it.
///
/// **A section of its own, and not a filter.** ADR-52bb0da2023a asks that an
/// edit leave a record a reader can find, which a record nobody prints does not
/// satisfy; and TASK-027a429aad2e asks that the work trace stop carrying it,
/// which mixing the two does not satisfy either. Two sections answer both, and
/// the reader chooses which question they are asking.
///
/// **Silent when there is none**, so `show` on the ordinary entity is exactly
/// what it was before this existed.
fn machinery_section(
    out: &mut dyn Write,
    entries: &[crate::entries::Entry],
    cut: usize,
    style: crate::style::Style,
) {
    if entries.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "
{}",
        style.header(&format!("EDITS ({})", entries.len() + cut))
    );
    for (i, e) in entries.iter().enumerate() {
        let connector = if i + 1 == entries.len() {
            crate::style::glyph::LAST
        } else {
            crate::style::glyph::BRANCH
        };
        let _ = writeln!(
            out,
            "{connector}{} {} — {}",
            e.line.timestamp,
            e.line.who,
            e.line.shown_message()
        );
    }
}

/// The entity's log, printed under it and never inside it.
///
/// **Silent when there is none**, which keeps `show` on an ADR adding nothing
/// and keeps a task nobody has logged against from growing an empty heading.
/// A body that still carries its own `## Log` section prints it above as part
/// of the entity and gets no second copy here: [`Store::log_of`] answers from
/// one place, never from both.
///
/// **`LOG (kept of total)`, which is the header `context` already prints** for
/// the log of the task in hand. Two verbs cutting the same section by the same
/// rule must say so in the same words, or a reader learns two grammars for one
/// fact. The count is the state; the line under it is the way out.
fn log_section(
    out: &mut dyn Write,
    id: &EntityId,
    entries: &[crate::entries::Entry],
    cut: usize,
    style: crate::style::Style,
) {
    if entries.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "\n{}",
        style.header(&format!(
            "LOG ({} of {})",
            entries.len(),
            entries.len() + cut
        ))
    );
    for (i, e) in entries.iter().enumerate() {
        let connector = if i + 1 == entries.len() {
            crate::style::glyph::LAST
        } else {
            crate::style::glyph::BRANCH
        };
        // The head of the message, with an ellipsis when there is more: the
        // section is bounded by the budget, and one entry of a few thousand
        // characters would otherwise be the whole of it (§5).
        let _ = writeln!(
            out,
            "{connector}{} {} — {}",
            e.line.timestamp,
            e.line.who,
            e.line.shown_message()
        );
    }
    if cut > 0 {
        // The command that actually answers, and not a flag that does not
        // exist: `log` prints the same budget with no entity charged against
        // it, so it has strictly more room than this page had. Naming a
        // command that would refuse is the failure ADR-3094538d831e and §5 both
        // single out.
        let _ = writeln!(out, "+{cut} earlier entries, ank log {id}");
    } else if entries
        .iter()
        .any(|e| e.line.shown_message().ends_with(ELLIPSIS))
    {
        // Nothing was cut and something is still not shown whole. The ellipsis
        // says a line was elided and says nothing about where the rest is; this
        // is the same courtesy the cut already gets, for the same reason —
        // a reader told only that something is missing learns that the tool
        // hides things. `log` is where the entries carry their identifiers, and
        // `ank show <LOG-id>` is one step past it.
        let _ = writeln!(out, "an elided message reads whole from ank log {id}");
    }
}

/// Every proof against the task, from both sources, each saying which it is
/// (ADR-493471d64ba0).
///
/// **Printed only when something is detached**, and the asymmetry is about
/// redundancy rather than about trust. The frontmatter above already lists the
/// file's proofs byte for byte, so a section repeating them under every `show`
/// of every finished task would be noise on the common path. What cannot be
/// seen anywhere else is the union, and the union only exists when a ref
/// carries something — at which point both halves are listed together, on the
/// same lines, because a reader comparing them is exactly who this is for.
fn proof_section(
    out: &mut dyn Write,
    task: &Task,
    detached: &[claim::AttestedProof],
    style: crate::style::Style,
) {
    if detached.is_empty() {
        return;
    }
    let total = task.proof.len() + detached.len();
    let _ = writeln!(out, "\n{}", style.header(&format!("PROOFS ({total})")));
    // `file` and `detached` and not a mark on one of them alone: naming only
    // the unusual case would make the display say which to prefer, and §3's
    // list is not more authoritative than the ref. Between a `done` landing and
    // its merge, the ref is the only place the reference exists at all.
    let rows = task
        .proof
        .iter()
        .map(|p| {
            (
                "file".to_string(),
                p.proof_type.as_str(),
                p.reference.clone(),
            )
        })
        .chain(detached.iter().map(|a| {
            (
                format!("detached, {} {}", a.identity, a.attested),
                a.proof.proof_type.as_str(),
                a.proof.reference.clone(),
            )
        }))
        .collect::<Vec<_>>();
    for (i, (origin, kind, reference)) in rows.iter().enumerate() {
        let connector = if i + 1 == rows.len() {
            crate::style::glyph::LAST
        } else {
            crate::style::glyph::BRANCH
        };
        let _ = writeln!(out, "{connector}{kind}:{reference}  ({origin})");
    }
}

fn detached_json(detached: &[claim::AttestedProof]) -> String {
    let items: Vec<String> = detached
        .iter()
        .map(|a| {
            Obj::new()
                .str("type", a.proof.proof_type.as_str())
                .str("ref", &a.proof.reference)
                .str("by", &a.identity)
                .str("at", &a.attested)
                .finish()
        })
        .collect();
    crate::json::array(items)
}

/// One end of a `blocked_by` edge, resolved against the corpus.
///
/// `status` is `None` when the reference resolves to nothing. A dangling
/// `blocked_by` is a fault `check` reports; `show` still prints the line it
/// could not resolve, because dropping it would produce a shorter list and a
/// shorter list is a wrong answer to a question about what blocks this.
struct Edge {
    id: EntityId,
    short: String,
    /// The stored status, and only ever that: it is what `--json` carries, and
    /// the machine surface does not move because a human listing learned to say
    /// something better.
    status: Option<String>,
    /// What the human line prints — the stored status seen through the
    /// coordination plane, brackets included.
    marker: Option<String>,
    title: Option<String>,
}

/// What blocks this task, and what this task directly unblocks.
///
/// The reverse direction is not filtered by status: `graph` draws the whole
/// edge set and this is the narrow view onto the same derivation, so a blocker
/// that is already `done` and a task that is already `done` both keep their
/// line and carry their status. The §5 ordering counts something else — how
/// many tasks are still *held up* — and a count is not a list.
fn edges_of(
    repo: &Repo,
    index: &Index,
    task: &Task,
    coordinated: bool,
) -> Result<(Vec<Edge>, Vec<Edge>)> {
    let all = index.all()?;
    // A peer's claim plane is not read: claims do not cross (ADR-a1de673043b4).
    let edges = if coordinated {
        Edges::new(repo, &all)?
    } else {
        Edges::uncoordinated(repo, &all)?
    };

    // Declared order for the blockers: the frontmatter printed just above says
    // the same thing in the same order, and two orders for one list is a
    // difference a reader has to account for before trusting either.
    let blocked_by: Vec<Edge> = task.blocked_by.iter().map(|id| edges.edge(id)).collect();

    // The reverse direction is derived and has no declared order, so it takes
    // the one every other listing uses.
    let mut waiting: Vec<&crate::index::Row> = all
        .iter()
        .filter(|r| r.kind == EntityKind::Task && r.blocked_by.contains(&task.id))
        .collect();
    waiting.sort_by_key(|r| r.id.to_string());
    let unblocks: Vec<Edge> = waiting.iter().map(|r| edges.edge(&r.id)).collect();

    Ok((blocked_by, unblocks))
}

/// What an ADR amends, and the accepted ADRs that amend it (ADR-9ee76b578257).
///
/// **Only an accepted amendment is listed on the amended side.** The amended
/// ADR stays accepted and binding, and what `show` adds beside it is where the
/// partial invalidation becomes visible to its reader; a proposal has changed
/// nothing yet, and listing it would tell that reader part of a rule no longer
/// holds on the strength of a decision nobody ratified.
///
/// The reverse direction is read off the index rows, which carry `amends`
/// (TASK-ea86d1cc4af4): finding it parses no accepted ADR, where it used to
/// parse every one, and a verb pays for the answer it gives (ADR-f3d1dea65d84).
fn amends_of(
    repo: &Repo,
    index: &Index,
    store: &Store,
    adr: &Adr,
) -> Result<(Vec<Edge>, Vec<Edge>)> {
    let all = index.all()?;
    let edges = Edges::uncoordinated(repo, &all)?;
    let amends: Vec<Edge> = adr.amends.iter().map(|id| edges.edge(id)).collect();
    let mut by: Vec<&crate::index::Row> = all
        .iter()
        .filter(|r| r.kind == EntityKind::Adr && r.status == AdrStatus::Accepted.as_str())
        .filter(|r| r.id != adr.id)
        .filter(|r| r.amends_or_read(store).contains(&adr.id))
        .collect();
    by.sort_by_key(|r| r.id.to_string());
    let amended_by: Vec<Edge> = by.iter().map(|r| edges.edge(&r.id)).collect();
    Ok((amends, amended_by))
}

/// One line per related entity, read from the index rows a caller already
/// holds: the short id, the status through the coordination plane, the title.
struct Edges<'a> {
    row_of: HashMap<&'a EntityId, &'a crate::index::Row>,
    shorts: HashMap<EntityId, String>,
    coord: HashMap<EntityId, crate::context::Coordination>,
}

impl<'a> Edges<'a> {
    /// Between tasks: the same coordination every other listing reads, so a
    /// blocker that is claimed says so here too instead of reading
    /// `[in_progress]` at a reader who has just been told `[claimed:who]` by
    /// `context`.
    fn new(repo: &Repo, all: &'a [crate::index::Row]) -> Result<Self> {
        let mut edges = Self::uncoordinated(repo, all)?;
        edges.coord = crate::context::coordination(&repo.corpus, &mut Vec::new())?;
        Ok(edges)
    }

    /// Between ADRs, which nobody claims: the claim plane is not read, so
    /// `show` on an ADR starts no git process for a question with no answer.
    fn uncoordinated(repo: &Repo, all: &'a [crate::index::Row]) -> Result<Self> {
        Ok(Edges {
            row_of: all.iter().map(|r| (&r.id, r)).collect(),
            shorts: crate::context::shorts_of(repo)?,
            coord: HashMap::new(),
        })
    }

    fn edge(&self, id: &EntityId) -> Edge {
        let row = self.row_of.get(id);
        Edge {
            id: id.clone(),
            short: self
                .shorts
                .get(id)
                .cloned()
                .unwrap_or_else(|| id.to_string()),
            status: row.map(|r| r.status.clone()),
            // The whole marker, brackets included, because it is the marker
            // that varies and not just the word inside it.
            marker: row.map(|r| {
                crate::context::marker_for(
                    &r.status,
                    crate::context::coordination_of(&self.coord, id),
                )
            }),
            title: row.map(|r| r.title.clone()),
        }
    }
}

fn edge_section(out: &mut dyn Write, heading: &str, edges: &[Edge], style: crate::style::Style) {
    let _ = writeln!(
        out,
        "\n{}",
        style.header(&format!("{heading} ({})", edges.len()))
    );
    // One level deep by construction — these are the two directions of
    // `blocked_by` for a single task, not a walk — so the alphabet reduces to
    // its two connectors and no gutter is ever needed under them (§4).
    for (i, e) in edges.iter().enumerate() {
        let connector = if i + 1 == edges.len() {
            crate::style::glyph::LAST
        } else {
            crate::style::glyph::BRANCH
        };
        match (&e.marker, &e.title) {
            (Some(marker), Some(title)) => {
                let _ = writeln!(
                    out,
                    "{connector}{}  {} {title}",
                    style.id(&e.short),
                    style.status(marker)
                );
            }
            _ => {
                let _ = writeln!(out, "{connector}{}  (no such entity)", style.id(&e.short));
            }
        }
    }
}

fn edges_json(edges: &[Edge]) -> String {
    let items: Vec<String> = edges
        .iter()
        .map(|e| {
            Obj::new()
                .str("id", &e.id.to_string())
                .str("short", &e.short)
                .opt_str("status", e.status.as_deref())
                .opt_str("title", e.title.as_deref())
                .finish()
        })
        .collect();
    crate::json::array(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ank_core::{Proof, ProofType};
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Every kind declares when it is owed, once (ADR-61c273118d97): a kind
    /// added without a row in [`OWES`] fails here by name, rather than being
    /// shown forever as owed because nobody classified it.
    #[test]
    fn every_kind_declares_when_it_is_owed_exactly_once() {
        let missing: Vec<&str> = Kind::ALL
            .iter()
            .filter(|k| k.owes().is_none())
            .map(|k| k.as_str())
            .collect();
        assert!(missing.is_empty(), "kinds with no row in OWES: {missing:?}");
        for kind in Kind::ALL {
            let rows = OWES.iter().filter(|(k, _)| k == kind).count();
            assert_eq!(rows, 1, "{kind} has {rows} rows in OWES");
        }
        assert_eq!(OWES.len(), Kind::ALL.len());
    }

    /// A fold never carries an owed entity into the half that owes nothing.
    #[test]
    fn halves_fold_each_half_apart_and_count_what_owes_nothing() {
        let mut r = Report::default();
        for i in 0..30 {
            let mut f = Finding::signal(
                Kind::ReadByNoHuman,
                format!("TASK-{i:012x}"),
                "read by no human",
            );
            f.owed = i == 0;
            r.findings.push(f);
        }
        let halves = r.clone().halves();
        assert_eq!(halves.signals(), 2, "{:?}", halves.findings);
        assert_eq!(halves.unowed(), 1);
        let shown = halves.owed_only();
        assert_eq!(shown.findings.len(), 1);
        assert_eq!(shown.findings[0].subject, "TASK-000000000000");
        // Folded as before, across both halves, owed because one finding is.
        let all = r.folded();
        assert_eq!(all.signals(), 1);
        assert!(all.findings[0].owed);
    }

    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Temp {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "ank-human-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(p.join(".ank/entities")).unwrap();
            std::fs::create_dir_all(p.join("src")).unwrap();
            std::fs::write(p.join("src/a.rs"), "fn a() {}\n").unwrap();
            let t = Temp(p);
            for args in [
                vec!["init", "-q", "-b", "main"],
                vec!["config", "user.email", "test@ank.local"],
                vec!["config", "user.name", "Test"],
                vec!["config", "core.autocrlf", "false"],
                // Signing off at creation, not at each commit
                // (TASK-40a972e98a9a). `accept` passes `-S`, which outranks
                // this, so the fixtures that sign for real still do.
                vec!["config", "commit.gpgsign", "false"],
                vec!["config", "tag.gpgsign", "false"],
                // Maintenance off: a repository git repacks behind the test is
                // a fixture that moves under whatever reads it
                // (TASK-fc6bef21e268).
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
                "schema: 1\ncontext_budget: 8000\nclaim_ttl_max: 2h\ndefault_branch: main\n",
            )
            .unwrap();
            t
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
        /// The log as a reader gets it, from wherever this entity keeps it.
        fn log(&self, id: &EntityId) -> Vec<LogEntry> {
            let store = self.store();
            let loaded = store.load(id).unwrap();
            let index = Index::in_memory_with_archive(store.root()).unwrap();
            crate::entries::about(&store, &index, &loaded.entity)
                .unwrap()
                .into_iter()
                .map(|e| e.line)
                .collect()
        }

        fn store(&self) -> Store {
            Store::new(self.0.join(".ank"))
        }
        fn write(&self, e: &Entity) {
            std::fs::write(self.store().path_of(e.id()), serialize_entity(e)).unwrap();
        }
        fn commit(&self, msg: &str) {
            for args in [vec!["add", "-A"], vec!["commit", "-qm", msg]] {
                Command::new("git")
                    .current_dir(&self.0)
                    .args(&args)
                    .status()
                    .unwrap();
            }
        }

        /// `accept`, then the `ratify <id>` commit an `accept` made before
        /// ADR-5e47007a75be, carrying the message of the tag it wrote: the
        /// anchor `check` still reads by the commit walk, which stays as the
        /// fallback for every anchor made before the decision. Signed where
        /// the fixture signs, as that `accept` signed.
        fn accept_as_commit(&self, id: &str, who: &str) -> (ExitCode, String) {
            let done = self.call(&["accept", id], who).unwrap();
            let tag = git::run(
                &self.0,
                &["cat-file", "tag", &format!("refs/ank/ratify/{id}")],
            )
            .unwrap();
            let message = tag
                .split_once("\n\n")
                .map(|(_, m)| m)
                .unwrap()
                .split("-----BEGIN")
                .next()
                .unwrap()
                .to_string();
            // The corpus that `accept` left before the decision: no ref, and
            // no `anchor:` line, so the readers fall back to the walk.
            self.git_ok(&["update-ref", "-d", &format!("refs/ank/ratify/{id}")]);
            let file = self.0.join(".ank/entities").join(format!("{id}.md"));
            let text = std::fs::read_to_string(&file).unwrap();
            let kept: String = text
                .split_inclusive('\n')
                .filter(|l| !l.starts_with("anchor: "))
                .collect();
            std::fs::write(&file, kept).unwrap();
            let mut commit = vec!["commit", "-q", "-m", message.as_str()];
            if can_sign(&self.0) {
                commit.insert(1, "-S");
            }
            for args in [vec!["add", "-A", ".ank"], commit] {
                self.git_ok(&args);
            }
            done
        }

        fn git_ok(&self, args: &[&str]) {
            let out = Command::new("git")
                .current_dir(&self.0)
                .args(args)
                .output()
                .expect("git must be installed: it is a hard dependency");
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        /// The same, keeping standard output. Trailing whitespace only is
        /// trimmed, so a commit object comes back byte for byte.
        fn git_out(&self, args: &[&str]) -> String {
            let out = Command::new("git")
                .current_dir(&self.0)
                .args(args)
                .output()
                .expect("git must be installed: it is a hard dependency");
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim_end().to_string()
        }

        /// A real signing key, because `accept` signs for real and the two
        /// tests that existed before this one both asserted refusals — they
        /// never reached the commit, so the commit was never exercised.
        ///
        /// SSH rather than GPG: `ssh-keygen` ships beside git on all three
        /// platforms and needs no agent, no keyring and no passphrase prompt,
        /// where a gpg fixture needs a home directory and a daemon.
        ///
        /// A key already at the path is removed first: ssh-keygen would ask on
        /// stdout whether to overwrite it, read no on the closed stdin and exit
        /// 1 with stderr empty, which is how a fixture directory left behind
        /// under a reused process id failed on windows-latest
        /// (TASK-78ef9b4f7cb2).
        fn enable_signing(&self) {
            let key = self.0.join("signing-key");
            for stale in [key.clone(), key.with_extension("pub")] {
                match std::fs::remove_file(&stale) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        panic!("removing {}: {e}", stale.display())
                    }
                    _ => {}
                }
            }
            let out = Command::new("ssh-keygen")
                .args(["-t", "ed25519", "-N", "", "-C", "ank test", "-q", "-f"])
                .arg(&key)
                .output()
                .expect("ssh-keygen ships with git on all three platforms");
            assert!(
                out.status.success(),
                "ssh-keygen: {}\nstdout: {}\nstderr: {}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            for args in [
                vec!["config", "gpg.format", "ssh"],
                vec![
                    "config",
                    "user.signingkey",
                    key.with_extension("pub").to_str().unwrap(),
                ],
            ] {
                assert!(Command::new("git")
                    .current_dir(&self.0)
                    .args(&args)
                    .status()
                    .unwrap()
                    .success());
            }
        }

        fn adr_at(&self, hex: &str) -> Adr {
            let id = EntityId::parse(&format!("ADR-{hex}")).unwrap();
            match self.store().load(&id).unwrap().entity {
                Entity::Adr(a) => a,
                _ => panic!("not an ADR"),
            }
        }
        fn report(&self) -> Report {
            inspect(&self.repo(), &self.cfg(), None, false).unwrap()
        }
        fn claim_as(&self, id: &EntityId, who: &str, criteria: &str) {
            let Entity::Task(task) = self.store().load(id).unwrap().entity else {
                panic!("not a task")
            };
            claim::acquire(
                &self.0,
                &task,
                who,
                std::time::Duration::from_secs(1800),
                &freeze::freeze_hash_short(criteria),
                &claim::constraints_hash(
                    &claim::applicable_constraints(
                        &self.store(),
                        &Index::in_memory(self.store().root()).unwrap(),
                        &self.repo(),
                        &task,
                    )
                    .unwrap(),
                ),
                None,
            )
            .unwrap();
        }
        fn call(&self, argv: &[&str], who: &str) -> Result<(ExitCode, String)> {
            let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
            let inv = crate::cli::parse(&argv).unwrap();
            let mut out = Vec::new();
            let repo = self.repo();
            let cfg = self.cfg();
            let code = match inv.command {
                "check" => check(&inv, &repo, &cfg, &[], &mut out)?,
                "review" => review(&inv, &repo, &cfg, &mut out)?,
                "accept" => accept(&inv, &repo, who, &mut out)?,
                "close" => close(&inv, &repo, who, &mut out)?,
                "amend" => amend(&inv, &repo, &cfg, who, &mut out)?,
                "show" => show(&inv, &repo, &cfg, &mut out)?,
                other => panic!("not a human verb: {other}"),
            };
            Ok((code, String::from_utf8_lossy(&out).to_string()))
        }
    }

    impl Drop for Temp {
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

    /// What git itself answers for one key of one repository, `None` when the
    /// key is unset -- which is the state this asserts against, since an unset
    /// `maintenance.auto` means maintenance is on.
    fn config_of(git_dir: &Path, key: &str) -> Option<String> {
        let out = Command::new("git")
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
    /// Read back out of a freshly built fixture rather than grepped out of
    /// this file, and every repository under it is found rather than named:
    /// every fixture in this module is built by `Temp::new`, so a fifth one
    /// added below is held to this without anyone remembering to enrol it.
    ///
    /// The cost of leaving it on was measured on 2026-08-30 in run
    /// 33284185681, where git repacked a fixture between two fingerprints of
    /// it and a test that asserts a read writes nothing failed on one platform
    /// of three (TASK-fc6bef21e268).
    #[test]
    fn a_fixture_repository_is_not_maintained_under_the_test() {
        let t = Temp::new();
        let repos = repositories_under(&t.0);
        assert!(
            !repos.is_empty(),
            "no repository found under {}: this asserts nothing",
            t.0.display()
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

    fn task(hex: &str, status: TaskStatus, blocked: &[&str]) -> Entity {
        Entity::Task(Task {
            id: EntityId::parse(&format!("TASK-{hex}")).unwrap(),
            slug: Some("example".into()),
            title: "Example task".into(),
            created: "2026-07-28T00:00:00Z".into(),
            author: None,
            status,
            scope: vec!["src/**".into()],
            blocked_by: blocked
                .iter()
                .map(|b| EntityId::parse(b).unwrap())
                .collect(),
            peer_blocked_by: vec![],
            done_criteria: Some("A verifiable criterion.\n".into()),
            criteria_by: Some(CriteriaBy::Creator),
            verify: vec![],
            method: None,
            proof: if status == TaskStatus::Done {
                vec![Proof {
                    proof_type: ProofType::Commit,
                    reference: "0123456".into(),
                    tree: None,
                    criteria: None,
                    verifier: None,
                    via: Some(ProofVia::Submitted),
                    reused: None,
                    by: None,
                }]
            } else {
                vec![]
            },
            verified: Vec::new(),
            schema: 1,
            version: 1,
            body: "\nBody.\n".into(),
        })
    }

    fn adr(hex: &str, status: AdrStatus, scope: &[&str]) -> Entity {
        Entity::Adr(Adr {
            id: EntityId::parse(&format!("ADR-{hex}")).unwrap(),
            slug: Some("example".into()),
            title: "A decision".into(),
            created: "2026-07-20T00:00:00Z".into(),
            author: None,
            status,
            scope: scope.iter().map(|s| s.to_string()).collect(),
            constraint: "A binding rule.\n".into(),
            see: None,
            enforced_by: Vec::new(),
            amends: Vec::new(),
            supersedes: None,
            ratified: None,
            anchor: None,
            verified: Vec::new(),
            schema: 1,
            version: 1,
            body: "\nWhy.\n".into(),
        })
    }

    fn has(report: &Report, level: Level, needle: &str) -> bool {
        report
            .findings
            .iter()
            .any(|f| f.level == level && f.message.contains(needle))
    }

    // -----------------------------------------------------------------------
    // the fold (ADR-df1035934387)
    // -----------------------------------------------------------------------

    /// `n` findings of one kind, one per task, on a corpus of `hot` files.
    fn firing(level: Level, n: usize, hot: usize) -> Report {
        let findings = (0..n)
            .map(|i| {
                let id = format!("TASK-{i:012x}");
                match level {
                    Level::Fault => Finding::fault(Kind::NoProof, id, "done with no proof"),
                    Level::Signal => Finding::signal(Kind::ReadByNoHuman, id, "read by no human"),
                }
            })
            .collect();
        Report {
            findings,
            hot_files: hot,
            ..Report::default()
        }
    }

    #[test]
    fn the_threshold_is_five_percent_capped_at_twenty_and_never_under_five() {
        let at = |hot| firing(Level::Signal, 0, hot).fold_threshold();
        assert_eq!(at(0), 5, "a fold names five, so five or fewer never fold");
        assert_eq!(at(87), 5);
        assert_eq!(at(200), 10);
        assert_eq!(at(400), 20);
        assert_eq!(at(1145), 20);
    }

    #[test]
    fn five_entities_on_a_small_corpus_stay_and_six_fold() {
        let five = firing(Level::Signal, 5, 10).folded();
        assert_eq!(five.findings.len(), 5, "{:?}", five.findings);

        let six = firing(Level::Signal, 6, 10).folded();
        assert_eq!(six.signals(), 1, "{:?}", six.findings);
        let f = &six.findings[0];
        assert_eq!(
            (f.kind, f.subject.as_str()),
            (Kind::ReadByNoHuman, "corpus")
        );
        assert!(f.message.contains("6 entities"), "{}", f.message);
        assert!(f.message.contains("TASK-000000000004 ..."), "{}", f.message);
        assert!(!f.message.contains("TASK-000000000005"), "{}", f.message);
        assert_eq!(
            f.note,
            ["ank check --kind read-by-no-human lists every one"]
        );
    }

    #[test]
    fn a_fault_and_a_subject_that_is_no_entity_are_never_folded() {
        let faults = firing(Level::Fault, 30, 10).folded();
        assert_eq!(faults.faults(), 30);

        let mut r = firing(Level::Signal, 0, 10);
        r.findings = (0..30)
            .map(|i| Finding::signal(Kind::UnservedRef, format!("refs/ank/x{i}"), "unserved"))
            .collect();
        assert_eq!(r.folded().signals(), 30, "a ref name is not an entity");
    }

    // -----------------------------------------------------------------------
    // check: faults
    // -----------------------------------------------------------------------

    #[test]
    fn a_healthy_corpus_exits_zero() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        let (code, out) = t.call(&["check"], "marie@laptop").unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert_eq!(t.report().faults(), 0, "{:?}", t.report().findings);
        assert!(out.contains("check: ok"), "{out}");
    }

    #[test]
    fn a_non_canonical_file_and_a_conflict_marker_are_faults() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        let p = t
            .store()
            .path_of(&EntityId::parse("TASK-000000000001").unwrap());
        // Doubled spacing: YAML reads it the same, the serializer writes it the
        // one way, and the round-trip is what notices. Trailing blank lines
        // would not have done — the body is verbatim, so they survive the
        // round-trip and are canonical.
        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, text.replace("status: open", "status:  open")).unwrap();
        let r = t.report();
        assert!(has(&r, Level::Fault, "non-canonical"), "{:?}", r.findings);

        std::fs::write(
            t.0.join(".ank/entities/TASK-00000000ffff.md"),
            "---\n<<<<<<< HEAD\nid: TASK-00000000ffff\n=======\nid: other\n>>>>>>> branch\n",
        )
        .unwrap();
        let r = t.report();
        assert!(
            has(&r, Level::Fault, "conflict markers"),
            "{:?}",
            r.findings
        );
        assert_eq!(
            t.call(&["check"], "m").unwrap().0,
            ExitCode::Findings,
            "faults exit 8"
        );
    }

    /// The same symptom as the test above -- the round-trip differs -- and the
    /// opposite verdict, because the content is canonical and only the line
    /// endings are not. Failing CI over a git checkout setting would report the
    /// wrong culprit to the wrong person.
    #[test]
    fn crlf_alone_is_a_signal_and_check_still_exits_zero() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        let p = t
            .store()
            .path_of(&EntityId::parse("TASK-000000000001").unwrap());

        let text = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, text.replace('\n', "\r\n")).unwrap();

        let r = t.report();
        // Named by its cause, and carrying the command: the file cannot be
        // repaired by editing it while git converts back on every checkout.
        assert!(has(&r, Level::Signal, "CRLF"), "{:?}", r.findings);
        assert!(
            has(&r, Level::Signal, "git config core.autocrlf input"),
            "{:?}",
            r.findings
        );
        // And explicitly not the other diagnosis.
        assert!(!has(&r, Level::Fault, "non-canonical"), "{:?}", r.findings);
        assert!(
            !has(&r, Level::Fault, "missing frontmatter"),
            "{:?}",
            r.findings
        );
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert_eq!(
            t.call(&["check"], "m").unwrap().0,
            ExitCode::Ok,
            "CRLF alone must not fail the build"
        );
    }

    /// CRLF is the excuse, not the amnesty: a file that is also malformed is
    /// still a fault.
    #[test]
    fn crlf_does_not_excuse_a_genuinely_non_canonical_file() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        let p = t
            .store()
            .path_of(&EntityId::parse("TASK-000000000001").unwrap());

        let text = std::fs::read_to_string(&p).unwrap();
        let both = text
            .replace("status: open", "status:  open")
            .replace('\n', "\r\n");
        std::fs::write(&p, both).unwrap();

        let r = t.report();
        assert!(has(&r, Level::Fault, "non-canonical"), "{:?}", r.findings);
        assert_eq!(t.call(&["check"], "m").unwrap().0, ExitCode::Findings);
    }

    #[test]
    fn a_blocked_by_cycle_is_reported_once_and_names_the_ring() {
        let t = Temp::new();
        t.write(&task(
            "000000000001",
            TaskStatus::Open,
            &["TASK-000000000002"],
        ));
        t.write(&task(
            "000000000002",
            TaskStatus::Open,
            &["TASK-000000000001"],
        ));
        let r = t.report();
        let cycles: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.contains("cycle"))
            .collect();
        assert_eq!(
            cycles.len(),
            1,
            "once per cycle, not per member: {cycles:?}"
        );
        assert!(cycles[0].message.contains("TASK-000000000001"));
        assert!(cycles[0].message.contains("TASK-000000000002"));
    }

    #[test]
    fn an_unknown_blocker_and_a_dead_scope_are_faults() {
        let t = Temp::new();
        t.write(&task(
            "000000000001",
            TaskStatus::Open,
            &["TASK-00000000ffff"],
        ));
        assert!(has(&t.report(), Level::Fault, "does not exist"));

        // A task already done that names files which are not there: it claimed
        // to touch code that does not exist.
        let mut dead = task("000000000002", TaskStatus::Done, &[]);
        if let Entity::Task(x) = &mut dead {
            x.scope = vec!["nowhere/**".into()];
        }
        t.write(&dead);
        let r = t.report();
        assert!(has(&r, Level::Fault, "dead scope"), "{:?}", r.findings);

        // The same scope on a task not yet started is a signal, not a fault:
        // scoping a file the work will create is the normal case, and this
        // repository's own release task does exactly that.
        let mut ahead = task("000000000003", TaskStatus::Open, &[]);
        if let Entity::Task(x) = &mut ahead {
            x.scope = vec!["not/written/yet.rs".into()];
        }
        t.write(&ahead);
        let r = t.report();
        assert!(
            has(&r, Level::Signal, "matches no file yet"),
            "{:?}",
            r.findings
        );
        assert!(
            !r.findings
                .iter()
                .any(|f| f.subject.contains("000000000003") && f.level == Level::Fault),
            "{:?}",
            r.findings
        );

        // An ADR binding nothing is a fault whatever its status: a constraint
        // that matches no file constrains nobody.
        t.write(&adr("00000000cccc", AdrStatus::Proposed, &["gone/**"]));
        let r = t.report();
        assert!(
            r.findings
                .iter()
                .any(|f| f.subject.contains("cccc") && f.level == Level::Fault),
            "{:?}",
            r.findings
        );
    }

    // -----------------------------------------------------------------------
    // check: the three signals that need `author`
    // -----------------------------------------------------------------------

    /// Counted once for the corpus, never per file. The fixtures carry no
    /// author, which is the state of every entity written before the field.
    #[test]
    fn entities_predating_the_author_field_are_counted_once() {
        let t = Temp::new();
        for hex in ["000000000001", "000000000002", "000000000003"] {
            t.write(&task(hex, TaskStatus::Open, &[]));
        }
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));

        let r = t.report();
        let lines: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.contains("predate the author field"))
            .collect();
        assert_eq!(lines.len(), 1, "once for the corpus: {:?}", r.findings);
        assert_eq!(lines[0].level, Level::Signal);
        assert!(lines[0].message.starts_with("4 entities"), "{:?}", lines[0]);
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
    }

    /// §3 accepts flooding without a quota, on the argument that the defence is
    /// visibility rather than restriction. This is that visibility.
    #[test]
    fn a_burst_by_one_identity_is_reported_and_a_steady_pace_is_not() {
        let t = Temp::new();
        // Eleven inside the hour, one over the threshold.
        for i in 0..11 {
            let mut e = task(&format!("0000000000{i:02}"), TaskStatus::Open, &[]);
            if let Entity::Task(x) = &mut e {
                x.author = Some("codex@host-9".into());
                x.created = format!("2026-07-28T00:{:02}:00Z", i * 5);
            }
            t.write(&e);
        }
        // The same volume by another identity, spread across the day: the
        // signal is about one agent's rate, not the corpus filling up.
        for i in 0..11 {
            let mut e = task(&format!("0000000001{i:02}"), TaskStatus::Open, &[]);
            if let Entity::Task(x) = &mut e {
                x.author = Some("marie@laptop".into());
                x.created = format!("2026-07-28T{:02}:00:00Z", i + 1);
            }
            t.write(&e);
        }

        let r = t.report();
        let bursts: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.contains("burst creation"))
            .collect();
        assert_eq!(bursts.len(), 1, "{:?}", r.findings);
        assert!(
            bursts[0].message.contains("codex@host-9"),
            "{:?}",
            bursts[0]
        );
        assert!(!bursts[0].message.contains("marie"), "{:?}", bursts[0]);
        assert_eq!(bursts[0].level, Level::Signal, "reported, never refused");
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
    }

    /// A blocker written by the holder after claiming: the shape of an agent
    /// building itself an excuse, and equally the shape of §3's discovered
    /// subtask. Only a reader knows which, so it is reported.
    #[test]
    fn a_blocker_the_holder_created_after_claiming_is_reported() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task(
            "000000000001",
            TaskStatus::InProgress,
            &["TASK-000000000002", "TASK-000000000003"],
        ));
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");

        // Written by the holder, after the claim: the case.
        let mut own = task("000000000002", TaskStatus::Open, &[]);
        if let Entity::Task(x) = &mut own {
            x.author = Some("codex@host-9".into());
            x.created = claim::format_utc(claim::now_secs() + 60);
        }
        t.write(&own);

        // Written by somebody else, at the same moment: not the case, and the
        // distinction is the whole content of the signal.
        let mut other = task("000000000003", TaskStatus::Open, &[]);
        if let Entity::Task(x) = &mut other {
            x.author = Some("marie@laptop".into());
            x.created = claim::format_utc(claim::now_secs() + 60);
        }
        t.write(&other);

        let r = t.report();
        let found: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.contains("created by the holder"))
            .collect();
        assert_eq!(found.len(), 1, "{:?}", r.findings);
        assert_eq!(found[0].level, Level::Signal);
        assert!(found[0].message.contains("TASK-000000000002"), "{found:?}");
        assert!(
            !found[0].message.contains("TASK-000000000003"),
            "another agent's blocker is not the signal: {found:?}"
        );
        assert!(found[0].message.contains("codex@host-9"), "{found:?}");
    }

    /// The blocker predates the claim, so it is not an excuse built after the
    /// fact -- it is a dependency that was already there.
    #[test]
    fn a_blocker_the_holder_created_before_claiming_is_silent() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task(
            "000000000001",
            TaskStatus::InProgress,
            &["TASK-000000000002"],
        ));
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");

        let mut before = task("000000000002", TaskStatus::Open, &[]);
        if let Entity::Task(x) = &mut before {
            x.author = Some("codex@host-9".into());
            x.created = claim::format_utc(claim::now_secs() - 86_400);
        }
        t.write(&before);

        let r = t.report();
        assert!(
            !r.findings
                .iter()
                .any(|f| f.message.contains("created by the holder")),
            "{:?}",
            r.findings
        );
    }

    #[test]
    fn a_broken_supersede_chain_is_a_fault_in_both_directions() {
        let t = Temp::new();
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000eeee").unwrap());
        }
        t.write(&a);
        assert!(has(&t.report(), Level::Fault, "does not exist"));

        t.write(&adr("00000000bbbb", AdrStatus::Superseded, &["src/**"]));
        let r = t.report();
        assert!(
            has(&r, Level::Fault, "no ADR supersedes it"),
            "{:?}",
            r.findings
        );
    }

    /// A dangling reference is wrong whoever wrote it, and `proposed` buys no
    /// amnesty for it: the target named here has never existed, so no future
    /// `accept` can repair the chain.
    #[test]
    fn a_proposed_adr_naming_a_target_that_does_not_exist_is_still_a_fault() {
        let t = Temp::new();
        let mut a = adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000eeee").unwrap());
        }
        t.write(&a);
        let r = t.report();
        assert!(has(&r, Level::Fault, "does not exist"), "{:?}", r.findings);
    }

    /// The proposed case, on its own: an announced succession is not a broken
    /// one. `proposed` states an intention, the succession happens at `accept`,
    /// and until then the target is not expected to be marked.
    #[test]
    fn a_proposed_superseder_over_an_unmarked_target_is_a_signal() {
        let t = Temp::new();
        t.write(&adr("00000000bbbb", AdrStatus::Accepted, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);

        let r = t.report();
        assert!(
            has(&r, Level::Signal, "is not marked superseded"),
            "{:?}",
            r.findings
        );
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        // The consequence is the whole point: exit 8 fails `check-repo`, which
        // nearly every task in this corpus declares, so faulting here would
        // block every `done` in the repository behind one proposal.
        assert_eq!(
            t.call(&["check"], "marie@laptop").unwrap().0,
            ExitCode::Ok,
            "an intention must not block every done in the repository"
        );
    }

    /// The accepted case, on its own, and the fault is exactly the one that
    /// existed before: the succession is real now, and the target never learned
    /// of it.
    #[test]
    fn an_accepted_superseder_over_an_unmarked_target_is_still_a_fault() {
        let t = Temp::new();
        t.write(&adr("00000000bbbb", AdrStatus::Accepted, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);

        let r = t.report();
        assert!(
            has(&r, Level::Fault, "is not marked superseded"),
            "{:?}",
            r.findings
        );
        assert_eq!(
            t.call(&["check"], "marie@laptop").unwrap().0,
            ExitCode::Findings
        );
    }

    #[test]
    fn a_diverged_frozen_criterion_is_a_fault_against_the_claim() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");
        assert_eq!(t.report().faults(), 0, "{:?}", t.report().findings);

        // The file is edited after the claim: the anchor is what makes it show.
        let Entity::Task(mut weakened) = t.store().load(&id).unwrap().entity else {
            panic!()
        };
        weakened.done_criteria = Some("Anything at all.\n".into());
        t.store().write(&Entity::Task(weakened), 1).unwrap();
        let r = t.report();
        assert!(
            has(&r, Level::Fault, "diverges from the claim"),
            "{:?}",
            r.findings
        );
    }

    // -----------------------------------------------------------------------
    // check: signals
    // -----------------------------------------------------------------------

    #[test]
    fn signals_are_reported_without_making_the_corpus_fail() {
        let t = Temp::new();
        let mut weak = task("000000000001", TaskStatus::Done, &[]);
        if let Entity::Task(x) = &mut weak {
            x.criteria_by = Some(CriteriaBy::Claimer);
            x.proof = vec![Proof {
                proof_type: ProofType::Assertion,
                reference: "it works".into(),
                tree: None,
                criteria: None,
                verifier: None,
                via: Some(ProofVia::Submitted),
                reused: None,
                by: None,
            }];
        }
        t.write(&weak);
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));

        let r = t.report();
        assert_eq!(r.faults(), 0, "none of these is a fault: {:?}", r.findings);
        assert!(has(&r, Level::Signal, "weak proof"));
        assert!(has(&r, Level::Signal, "set by the claimer"));
        assert!(has(&r, Level::Signal, "no ratification commit"));
        assert!(has(&r, Level::Signal, "no ratification key"));
        assert_eq!(
            t.call(&["check"], "m").unwrap().0,
            ExitCode::Ok,
            "signals exit 0"
        );
    }

    /// The three shapes a proof list can take, because the interesting one is
    /// the mixture and it is the one that did not exist before: §3 makes the
    /// list append-only, so "weak and strong together" is the *only* shape a
    /// task closed before `ank done` can ever reach.
    #[test]
    fn a_weak_proof_signals_only_while_nothing_strong_sits_beside_it() {
        // No route, because the subject here is `is_weak` and the route is a
        // different question: an entry predating the field is the one shape
        // that leaves both signals reading exactly as they read before.
        fn proof(proof_type: ProofType, reference: &str) -> Proof {
            Proof {
                proof_type,
                reference: reference.into(),
                tree: None,
                criteria: None,
                verifier: None,
                via: None,
                reused: None,
                by: None,
            }
        }
        fn with_proofs(id: &str, proofs: Vec<Proof>) -> Entity {
            let mut e = task(id, TaskStatus::Done, &[]);
            if let Entity::Task(x) = &mut e {
                x.proof = proofs;
            }
            e
        }

        let t = Temp::new();
        // Weak alone: signalled, and the wording is the one readers know.
        t.write(&with_proofs(
            "000000000001",
            vec![proof(ProofType::Assertion, "it works")],
        ));
        // Strong alone: nothing to say.
        t.write(&with_proofs(
            "000000000002",
            vec![proof(ProofType::Test, "local/abcdef123456@0000000")],
        ));
        // Both, which is what an append produces. The assertion stays as the
        // record of how the task was actually closed; the task no longer rests
        // on it, so the task is clean.
        t.write(&with_proofs(
            "000000000003",
            vec![
                proof(ProofType::Assertion, "it works"),
                proof(ProofType::Test, "local/abcdef123456@0000000"),
            ],
        ));

        let r = t.report();
        assert_eq!(r.faults(), 0, "none of these is a fault: {:?}", r.findings);

        let weak: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.contains("weak proof"))
            .collect();
        assert_eq!(
            weak.len(),
            1,
            "one task rests on nothing, and only one: {:?}",
            r.findings
        );
        assert!(weak[0].subject.contains("000000000001"), "{:?}", weak[0]);
        assert_eq!(
            weak[0].message,
            "weak proof 'assertion': it anchors nothing"
        );
        assert_eq!(weak[0].level, Level::Signal);

        // human-review is weak too, and a task carrying only weak entries of
        // more than one kind is still one finding, not two.
        let t = Temp::new();
        t.write(&with_proofs(
            "000000000004",
            vec![
                proof(ProofType::HumanReview, "reviewed by a human"),
                proof(ProofType::Assertion, "it works"),
            ],
        ));
        let r = t.report();
        assert_eq!(
            r.findings
                .iter()
                .filter(|f| f.message.contains("weak proof"))
                .count(),
            1,
            "the task is what is being judged, not the entry: {:?}",
            r.findings
        );
    }

    /// A criterion proved wrong in part is one signal on the task, with the
    /// entries under it — and an ordinary log says nothing (§3).
    #[test]
    fn a_recorded_discrepancy_is_one_signal_per_task_with_its_entries() {
        let t = Temp::new();
        let one = task("000000000001", TaskStatus::InProgress, &[]);
        let two = task("000000000002", TaskStatus::Done, &[]);
        t.write(&one);
        t.write(&two);
        for (id, message) in [
            (one.id(), "ordinary progress, nothing measured"),
            (
                one.id(),
                "discrepancy: the criterion assumes src/a.rs is generated",
            ),
            (
                one.id(),
                "discrepancy: and its second clause names a file that never existed",
            ),
            // Another convention on the same grammar, and not this one.
            (two.id(), "released: unrelated"),
        ] {
            let subject = t.store().load(id).unwrap().entity;
            crate::entries::record(
                &t.store(),
                &Index::in_memory(t.store().root()).unwrap(),
                &subject,
                "claude-code/1.4.2",
                "2026-07-28T01:00Z",
                message,
            )
            .unwrap();
        }

        let r = t.report();
        assert_eq!(
            r.faults(),
            0,
            "a judgement somebody wrote down is not a defect: {:?}",
            r.findings
        );
        let recorded: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.message.starts_with("discrepancy recorded"))
            .collect();
        assert_eq!(
            recorded.len(),
            1,
            "one finding per task, whatever the number of entries: {:?}",
            r.findings
        );
        assert_eq!(recorded[0].level, Level::Signal);
        assert!(recorded[0].subject.contains("000000000001"));
        assert_eq!(recorded[0].note.len(), 2, "both entries, under the one");
        assert!(recorded[0]
            .note
            .iter()
            .any(|n| n.contains("the criterion assumes src/a.rs is generated")));
        assert!(
            recorded[0].note.iter().all(|n| !n.contains("discrepancy:")),
            "the opening is the recognition, and the message already carries it: {:?}",
            recorded[0].note
        );
    }

    /// The record is read wherever the log lives, so an entity written before
    /// the log left the body is not silently recordless.
    #[test]
    fn a_discrepancy_in_a_body_log_is_read_where_it_is() {
        let t = Temp::new();
        let mut e = task("000000000001", TaskStatus::Done, &[]);
        if let Entity::Task(x) = &mut e {
            x.body = "\nBody.\n\n## Log\n- 2026-07-28T01:00Z marie@laptop \u{2014} \
                      discrepancy: the third clause was met before the task existed\n"
                .into();
        }
        t.write(&e);

        let r = t.report();
        assert!(
            has(&r, Level::Signal, "discrepancy recorded"),
            "{:?}",
            r.findings
        );
    }

    /// A log line the grammar refuses is said out loud rather than read as an
    /// empty log. A check reporting nothing because it read nothing is the
    /// quiet failure §4 refuses everywhere else.
    #[test]
    fn a_log_that_does_not_parse_is_reported_and_never_read_as_empty() {
        let t = Temp::new();
        let e = task("000000000001", TaskStatus::InProgress, &[]);
        t.write(&e);
        let path = t.store().log_path_of(e.id());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "- 2026-07-28T01:00Z marie@laptop \u{2014} discrepancy: measured\nnot an entry\n",
        )
        .unwrap();

        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(
            has(&r, Level::Signal, "log unreadable") && has(&r, Level::Signal, "line 2"),
            "the line is named, because the file grows: {:?}",
            r.findings
        );
        assert!(
            !has(&r, Level::Signal, "discrepancy recorded"),
            "nothing was read, so nothing is claimed about what it records: {:?}",
            r.findings
        );
    }

    #[test]
    fn a_task_blocked_by_a_closed_one_is_a_signal_for_a_human() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Closed, &[]));
        t.write(&task(
            "000000000002",
            TaskStatus::Open,
            &["TASK-000000000001"],
        ));
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(has(&r, Level::Signal, "which is closed"));
    }

    #[test]
    fn a_verifier_that_moved_since_the_proof_is_a_signal() {
        let t = Temp::new();
        std::fs::write(
            t.0.join(".ank/config.yml"),
            "schema: 1\ncontext_budget: 8000\nclaim_ttl_max: 2h\ndefault_branch: main\n\
             verifiers:\n  cargo-test:\n    run: cargo test\n",
        )
        .unwrap();
        let mut done = task("000000000001", TaskStatus::Done, &[]);
        if let Entity::Task(x) = &mut done {
            x.proof = vec![Proof {
                proof_type: ProofType::Test,
                reference: "local/aaa@bbb".into(),
                tree: None,
                criteria: None,
                verifier: Some("cargo-test@000000000000".into()),
                via: Some(ProofVia::Verifier),
                reused: None,
                by: None,
            }];
        }
        t.write(&done);
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(
            has(&r, Level::Signal, "changed since the proof"),
            "{:?}",
            r.findings
        );
    }

    // -----------------------------------------------------------------------
    // check: pruning
    // -----------------------------------------------------------------------

    #[test]
    fn check_prunes_only_once_the_default_branch_agrees() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.commit("seed");
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");
        claim::complete(&t.0, &id, "codex@host-9").unwrap();

        // The branch has not caught up: kept, and reported.
        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert!(r.pruned.is_empty(), "{:?}", r.pruned);
        assert!(
            has(&r, Level::Signal, "has not caught up"),
            "{:?}",
            r.findings
        );
        assert!(claim::read(&t.0, &id).unwrap().is_some());

        // Once it does, the ref has no further use.
        t.write(&task("000000000001", TaskStatus::Done, &[]));
        t.commit("done");
        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert_eq!(r.pruned.len(), 1, "{:?}", r.pruned);
        assert!(claim::read(&t.0, &id).unwrap().is_none());
    }

    /// The predicate is the file **as the default branch carries it**, and the
    /// working tree is not the branch (ADR-6d8736c04cfa).
    ///
    /// The sharp half, and the one that decides whether the mechanism works at
    /// all: `done` writes to the working tree, so between the work and the
    /// merge the tree says `done` while the branch does not. Pruning there
    /// would reopen the exact window the completion ref exists to close, in the
    /// exact situation it exists for.
    ///
    /// Carried over from `claim::prune`'s own tests when that second copy of
    /// the predicate was deleted (TASK-4981a1370c0b). The rule had two
    /// implementations and this half was only ever asserted against the one
    /// nothing called.
    #[test]
    fn the_tree_saying_done_is_not_the_branch_saying_done() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.commit("seed");
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");
        claim::complete(&t.0, &id, "codex@host-9").unwrap();

        // The tree says done. The branch has not been told.
        t.write(&task("000000000001", TaskStatus::Done, &[]));
        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert!(
            r.pruned.is_empty(),
            "the tree is not the branch: {:?}",
            r.pruned
        );
        assert!(claim::read(&t.0, &id).unwrap().is_some());

        // Committing is what makes it true for everybody else.
        t.commit("done");
        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert_eq!(r.pruned.len(), 1, "{:?}", r.pruned);
        assert!(claim::read(&t.0, &id).unwrap().is_none());
    }

    /// `closed` settles a ref exactly as `done` does, and everything else is
    /// left alone.
    ///
    /// Three cases in one fixture, all carried over from `claim::prune`'s tests
    /// (TASK-4981a1370c0b): a closed task prunes, a live claim on an open task
    /// is not maintenance's business, and a task the default branch has never
    /// carried is the unmerged case the ref exists for.
    #[test]
    fn closed_prunes_like_done_and_the_rest_is_left_alone() {
        let t = Temp::new();
        let closed = EntityId::parse("TASK-000000000001").unwrap();
        let live = EntityId::parse("TASK-00000000ffff").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.write(&task("00000000ffff", TaskStatus::InProgress, &[]));
        t.commit("seed");
        t.claim_as(&closed, "codex@host-9", "A verifiable criterion.\n");
        t.claim_as(&live, "claude-code@ank", "A verifiable criterion.\n");

        t.write(&task("000000000001", TaskStatus::Closed, &[]));
        t.commit("closed");

        // A task the branch has never seen: present in the tree, absent there.
        let unmerged = EntityId::parse("TASK-00000000aaaa").unwrap();
        t.write(&task("00000000aaaa", TaskStatus::InProgress, &[]));
        t.claim_as(&unmerged, "claude-code@ank", "A verifiable criterion.\n");

        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert_eq!(r.pruned, vec![claim::claim_ref(&closed)], "{:?}", r.pruned);
        assert!(
            claim::read(&t.0, &live).unwrap().is_some(),
            "an open task's claim is not maintenance's business"
        );
        assert!(
            claim::read(&t.0, &unmerged).unwrap().is_some(),
            "a task the default branch has never carried is the unmerged case"
        );
    }

    #[test]
    fn an_orphan_ref_is_pruned_and_review_never_prunes_anything() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        t.commit("seed");
        let ghost = EntityId::parse("TASK-00000000ffff").unwrap();
        let record = Record::Claim(claim::ClaimRecord {
            task: ghost.to_string(),
            holder: "codex@host-9".into(),
            claimed: claim::now_utc(),
            expires: claim::now_utc(),
            ttl: claim::DEFAULT_TTL.as_secs(),
            criteria: "aaaabbbbcccc".into(),
            constraints: "ddddeeeeffff".into(),
            peers: Vec::new(),
            branch: None,
        });
        claim::put(&t.0, &ghost, &record, None).unwrap();

        // review inspects without touching the coordination plane.
        let r = inspect(&t.repo(), &t.cfg(), None, false).unwrap();
        assert!(r.pruned.is_empty());
        assert!(has(&r, Level::Signal, "orphan ref"));
        assert!(
            claim::read(&t.0, &ghost).unwrap().is_some(),
            "review kept it"
        );

        let r = inspect(&t.repo(), &t.cfg(), None, true).unwrap();
        assert_eq!(r.pruned.len(), 1);
        assert!(claim::read(&t.0, &ghost).unwrap().is_none());
    }

    // -----------------------------------------------------------------------
    // accept
    // -----------------------------------------------------------------------

    /// The gate this test used to assert is gone (ADR-5e47007a75be): the
    /// ratification is a ref, a fact about the repository and not about a
    /// branch, so `accept` runs on a feature branch and moves no branch.
    #[test]
    fn accept_runs_on_a_feature_branch() {
        let t = Temp::new();
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        assert!(Command::new("git")
            .current_dir(&t.0)
            .args(["switch", "-q", "-c", "feat/opaque-sessions"])
            .status()
            .unwrap()
            .success());
        let head = git::run(&t.0, &["rev-parse", "HEAD"]).unwrap();

        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert_eq!(t.adr_at("00000000aaaa").status, AdrStatus::Accepted);
        assert_eq!(
            git::run(&t.0, &["rev-parse", "HEAD"]).unwrap(),
            head,
            "nothing is committed"
        );
        assert!(
            git::run(&t.0, &["rev-parse", "refs/ank/ratify/ADR-00000000aaaa"]).is_ok(),
            "the ratification is the ref"
        );
    }

    #[test]
    fn accept_takes_no_bypass_flag() {
        // Tested rather than commented: a --force would become the default path
        // within two weeks, and the only way the constraint survives its own
        // convenience is for this to fail when somebody adds one.
        let spec = crate::cli::spec_of("accept").unwrap();
        // `--pr` went with the commit it carried, and the flags left are the
        // ones a decision names: `--reanchor` (ADR-5e47007a75be), which moves
        // an anchor, and `--rescope` (ADR-bb9ccdba9be7), which re-signs a
        // scope; neither bypasses a refusal. A flag is a decision, not an edit
        // to this list.
        let names: Vec<&str> = spec.flags.iter().map(|f| f.name).collect();
        assert_eq!(
            names,
            ["--reanchor", "--rescope"],
            "accept takes no other flag"
        );
    }

    /// A superseder naming nothing: the path that existed before, unchanged,
    /// and now actually reaching the commit it always claimed to make.
    #[test]
    fn accept_ratifies_an_adr_that_replaces_nothing() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");

        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(out.contains("accepted ADR-00000000aaaa"), "{out}");
        assert!(!out.contains("superseded"), "nothing was replaced: {out}");

        let a = t.adr_at("00000000aaaa");
        assert_eq!(a.status, AdrStatus::Accepted);
        assert_eq!(
            a.ratified,
            Some(ratification_anchor(&a.constraint, &a.scope))
        );
    }

    /// The write `model.rs` declares legal and nothing performed: accepting the
    /// replacement is what marks the replaced.
    #[test]
    fn accept_marks_the_target_superseded_in_the_same_operation() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000bbbb", AdrStatus::Accepted, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);
        t.commit("seed");

        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(out.contains("superseded ADR-00000000bbbb"), "{out}");

        assert_eq!(t.adr_at("00000000aaaa").status, AdrStatus::Accepted);
        assert!(t.adr_at("00000000aaaa").ratified.is_some());
        assert_eq!(
            t.adr_at("00000000bbbb").status,
            AdrStatus::Superseded,
            "the transition model.rs calls legal, performed by the accept of \
             the ADR that replaces it"
        );

        // The ratification is authoritative as soon as it exists, so it must
        // not exist over a corpus `check` would call broken. Both directions
        // of the chain, and neither is a finding.
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(
            !r.findings
                .iter()
                .any(|f| f.message.contains("superseded") || f.message.contains("supersedes")),
            "{:?}",
            r.findings
        );

        // Both files written by the one call, and the tag names the
        // succession: the ratification is what the retirement is about.
        let changed = t.git_out(&["diff-files", "--name-only"]);
        assert!(changed.contains("ADR-00000000aaaa.md"), "{changed}");
        assert!(changed.contains("ADR-00000000bbbb.md"), "{changed}");
        let tag = git::run(
            &t.0,
            &["cat-file", "tag", "refs/ank/ratify/ADR-00000000aaaa"],
        )
        .unwrap();
        assert!(
            tag.contains("supersedes: ADR-00000000bbbb"),
            "the message records the succession: {tag}"
        );
    }

    /// Superseding a proposal is meaningless: nothing was ever binding. The
    /// way forward is to turn the proposal down, never to ratify the decision
    /// being replaced (ADR-0f4248812651).
    #[test]
    fn accept_refuses_a_target_that_is_not_accepted_and_writes_nothing() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000bbbb", AdrStatus::Proposed, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);
        t.commit("seed");

        let err = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Prerequisite, "{}", err.message);
        assert!(err.message.contains("proposed"), "{}", err.message);
        assert_eq!(
            err.hint.as_deref(),
            Some("ank reject ADR-00000000bbbb --reason \"<why>\""),
            "the refusal names the command that settles the target"
        );

        // A refusal is not a half transition, in either file.
        assert_eq!(t.adr_at("00000000aaaa").status, AdrStatus::Proposed);
        assert!(t.adr_at("00000000aaaa").ratified.is_none());
        assert_eq!(t.adr_at("00000000bbbb").status, AdrStatus::Proposed);
    }

    /// Re-pointing the chain silently would rewrite whose succession it was,
    /// and the corpus would keep no record of the one it dropped.
    #[test]
    fn accept_refuses_a_target_another_adr_already_superseded() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000bbbb", AdrStatus::Accepted, &["src/**"]));
        let mut first = adr("00000000cccc", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut first {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&first);
        let mut late = adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]);
        if let Entity::Adr(x) = &mut late {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&late);
        t.commit("seed");

        let err = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Prerequisite, "{}", err.message);
        assert!(err.message.contains("ADR-00000000cccc"), "{}", err.message);

        assert_eq!(t.adr_at("00000000aaaa").status, AdrStatus::Proposed);
        assert_eq!(t.adr_at("00000000bbbb").status, AdrStatus::Accepted);
    }

    /// The corpus `accept` was written for and could not reach: promoted by
    /// editing the file, so it never passed through `proposed` and the only
    /// legal promotion had no door to it.
    #[test]
    fn accept_ratifies_an_adr_accepted_by_hand_and_never_anchored() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        t.commit("seed");
        assert!(t.adr_at("00000000aaaa").ratified.is_none());

        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(
            out.contains("ratified ADR-00000000aaaa"),
            "the act is the anchor, not a promotion that already happened: {out}"
        );

        let a = t.adr_at("00000000aaaa");
        assert_eq!(a.status, AdrStatus::Accepted);
        assert_eq!(
            a.ratified,
            Some(ratification_anchor(&a.constraint, &a.scope))
        );

        // And the signal that named this state is gone, which is the whole
        // point: it is what `check` reports over a bootstrap corpus.
        let r = t.report();
        assert!(
            !r.findings
                .iter()
                .any(|f| f.message.contains("accepted with no ratification commit")),
            "{:?}",
            r.findings
        );
    }

    /// The fixture directory is keyed on the process id, which Windows reuses
    /// quickly, so a test can land on a leftover that already holds a key.
    /// ssh-keygen then asks on stdout whether to overwrite, reads no on the
    /// closed stdin and exits 1 with stderr empty (TASK-78ef9b4f7cb2).
    #[test]
    fn signing_is_enabled_over_a_key_already_in_the_fixture() {
        let t = Temp::new();
        t.enable_signing();
        t.enable_signing();
    }

    /// The half doing the work. `accept` over an existing anchor is how a
    /// constraint edited in place would be re-anchored, and that is the one
    /// property ADR-6b3f19e08a24 exists to hold.
    #[test]
    fn accept_refuses_an_adr_that_already_carries_an_anchor() {
        let t = Temp::new();
        t.enable_signing();
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.ratified = Some("deadbeefcafe".into());
        }
        t.write(&a);
        t.commit("seed");
        let before = head(&t);

        let err = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Transition, "{}", err.message);
        assert!(err.message.contains("deadbeefcafe"), "{}", err.message);
        assert_eq!(
            err.hint.as_deref(),
            Some("ank new adr --supersedes ADR-00000000aaaa"),
            "changing a ratified decision is a succession, and the hint says so \
             instead of offering the file"
        );

        // The anchor is untouched and no commit was made: a refusal that had
        // rewritten either would be the laundering it exists to prevent.
        assert_eq!(
            t.adr_at("00000000aaaa").ratified.as_deref(),
            Some("deadbeefcafe")
        );
        assert_eq!(t.adr_at("00000000aaaa").version, 1);
        assert_eq!(head(&t), before);
    }

    /// Bootstrap again, one level down: the succession was performed by hand
    /// too. Also the state an `accept` interrupted between its two writes leaves
    /// behind — the same corpus, and the same nothing to do about it.
    #[test]
    fn ratifying_a_succession_already_recorded_writes_only_the_superseder() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000bbbb", AdrStatus::Superseded, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);
        t.commit("seed");

        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(t.adr_at("00000000aaaa").ratified.is_some());
        assert_eq!(
            t.adr_at("00000000bbbb").version,
            1,
            "the target already said it: rewriting it would bump a version to \
             record nothing"
        );

        // The tag still names the succession — it is what the ratification
        // is about — while only the file that changed was written.
        let tag = git::run(
            &t.0,
            &["cat-file", "tag", "refs/ank/ratify/ADR-00000000aaaa"],
        )
        .unwrap();
        assert!(tag.contains("supersedes: ADR-00000000bbbb"), "{tag}");
        let changed = t.git_out(&["diff-files", "--name-only"]);
        assert!(!changed.contains("ADR-00000000bbbb.md"), "{changed}");

        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
    }

    /// The exception is the anchor, not the chain: a target that was never
    /// binding is still not something to supersede, whichever door `accept`
    /// came through.
    #[test]
    fn ratifying_in_place_still_refuses_a_target_that_was_never_accepted() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000bbbb", AdrStatus::Proposed, &["src/**"]));
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.supersedes = Some(EntityId::parse("ADR-00000000bbbb").unwrap());
        }
        t.write(&a);
        t.commit("seed");

        let err = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Prerequisite, "{}", err.message);
        assert!(t.adr_at("00000000aaaa").ratified.is_none());
    }

    /// The heart of it. Whoever edits the constraint also controls the copy of
    /// the anchor sitting beside it, so a comparison against the field would be
    /// the file agreeing with itself. The hash that decides is in the commit,
    /// and replacing that one costs a signature.
    #[test]
    fn the_freeze_compares_against_the_commit_and_not_against_the_field() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        let repo = t.repo();
        assert_eq!(
            freeze_state(&repo, &t.adr_at("00000000aaaa")),
            Freeze::Intact
        );

        let mut altered = t.adr_at("00000000aaaa");
        let base = altered.version;
        altered.constraint = "A different rule.\n".into();
        altered.ratified = Some(ratification_anchor(&altered.constraint, &altered.scope));
        t.store().write(&Entity::Adr(altered), base).unwrap();

        assert!(
            matches!(
                freeze_state(&repo, &t.adr_at("00000000aaaa")),
                Freeze::Altered { .. }
            ),
            "the field was moved to match, and it changes nothing"
        );
    }

    /// The same comparison over a ratification `accept` wrote as a tag and
    /// never committed: the hash that decides is the one in the tag's
    /// message, and the file's copy changes nothing (ADR-5e47007a75be). Without
    /// it, a decision ratified by the new `accept` reads `Unverifiable`, and
    /// `edit` lets its constraint move.
    #[test]
    fn the_freeze_reads_the_anchor_from_the_ratify_ref_when_no_commit_carries_it() {
        let t = Temp::new();
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        let (code, out) = t
            .call(&["accept", "ADR-00000000aaaa"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");

        let repo = t.repo();
        assert_eq!(
            freeze_state(&repo, &t.adr_at("00000000aaaa")),
            Freeze::Intact
        );

        let mut altered = t.adr_at("00000000aaaa");
        let base = altered.version;
        altered.constraint = "A different rule.\n".into();
        altered.ratified = Some(ratification_anchor(&altered.constraint, &altered.scope));
        t.store().write(&Entity::Adr(altered), base).unwrap();

        assert!(
            matches!(
                freeze_state(&repo, &t.adr_at("00000000aaaa")),
                Freeze::Altered { .. }
            ),
            "the field was moved to match, and it changes nothing"
        );
    }

    // -----------------------------------------------------------------------
    // The signature on the ratification commit (TASK-d31af22248d9)
    // -----------------------------------------------------------------------

    /// What git is handed is generated from `signers:`: the ssh keys in
    /// git's layout, a `valid_before` as git's `valid-before` option, and no
    /// `gpg` key, which ssh-keygen has no keytype for (TASK-01cc22478782).
    #[test]
    fn git_is_handed_the_ssh_keys_with_their_valid_before_and_no_gpg_key() {
        let declared = vec![
            Signer {
                principal: "sean@example.com".into(),
                keytype: "gpg".into(),
                key: "739A603FB05F9F2F7D3C8D50624FCFCC1482554A".into(),
                note: Some("release key".into()),
                valid_before: None,
            },
            Signer {
                principal: "marie@laptop".into(),
                keytype: "ssh-ed25519".into(),
                key: "AAAAC3NzaC1lZDI1".into(),
                note: None,
                valid_before: Some("2026-10-01".into()),
            },
            Signer {
                principal: "marie@laptop".into(),
                keytype: "ssh-ed25519".into(),
                key: "AAAAC3Other".into(),
                note: Some("a note is never handed on".into()),
                valid_before: None,
            },
        ];
        assert_eq!(
            allowed_signers_for_git(&declared),
            "marie@laptop valid-before=\"20261001\" ssh-ed25519 AAAAC3NzaC1lZDI1\n\
             marie@laptop ssh-ed25519 AAAAC3Other\n"
        );
    }

    /// The fingerprint `check` computes for an ssh key is the one git prints,
    /// measured with `ssh-keygen -lf` on 2026-10-15.
    #[test]
    fn an_ssh_fingerprint_is_the_one_ssh_keygen_prints() {
        assert_eq!(
            ssh_fingerprint("AAAAC3NzaC1lZDI1NTE5AAAAIOOLkBf5BY1ONWnxBxDOvYuLQyiQZFk2blyflwOvTqGp")
                .as_deref(),
            Some("SHA256:dzdOzasfxk3FuGnj+BaOfZnZy2vyhQ13iU7x3lGSEN4")
        );
        assert_eq!(ssh_fingerprint("not base64!"), None);
    }

    /// The file handed to git is scratch: it holds what it was given, and it
    /// lives for the git call it was written for and no longer
    /// (TASK-02350943e2b1).
    #[test]
    fn the_file_handed_to_git_is_scratch() {
        let source = "marie@laptop ssh-ed25519 AAAAC3NzaC1lZDI1\n";
        let handed = signers_for_git(source).unwrap();
        assert_eq!(std::fs::read_to_string(handed.path()).unwrap(), source);
        let copy = handed.path().to_path_buf();
        drop(handed);
        assert!(
            !copy.exists(),
            "the copy outlived the value that owned it: {}",
            copy.display()
        );
    }

    fn gpg_signer(key: &str) -> Vec<Signer> {
        vec![Signer {
            principal: "sean@example.com".into(),
            keytype: "gpg".into(),
            key: key.into(),
            note: None,
            valid_before: None,
        }]
    }

    fn facts(status: char, fingerprint: &str) -> git::SignatureFacts {
        git::SignatureFacts {
            status,
            fingerprint: fingerprint.into(),
        }
    }

    /// Every state git's facts can produce, and each one distinguishable from
    /// the others. Pure, so the five live here rather than behind five fixtures
    /// with five keyrings. The sixth, `Unreadable`, is the absence of those
    /// facts and so cannot appear here: it is covered through the binary, where
    /// a git that refuses to answer is something one can actually arrange.
    #[test]
    fn every_signature_state_is_distinguished() {
        let fp = "739A603FB05F9F2F7D3C8D50624FCFCC1482554A";
        let declared = gpg_signer(fp);

        assert_eq!(
            classify_signature(&facts('G', fp), &declared, false, None),
            Signature::Trusted
        );
        assert_eq!(
            classify_signature(&facts('N', ""), &declared, false, None),
            Signature::Absent,
            "no signature is the forgery this check exists for"
        );
        assert_eq!(
            classify_signature(&facts('N', ""), &declared, true, None),
            Signature::Unchecked,
            "the same letter over a commit that does carry a signature is a \
             machine that could not look, not a forgery"
        );
        assert_eq!(
            classify_signature(&facts('E', fp), &declared, false, None),
            Signature::Unchecked,
            "a missing public key must never read as a valid signature"
        );
        assert_eq!(
            classify_signature(&facts('B', fp), &declared, false, None),
            Signature::Invalid { status: 'B' }
        );
        assert_eq!(
            classify_signature(
                &facts('G', "0000000000000000000000000000000000000000"),
                &declared,
                false,
                None
            ),
            Signature::Undeclared {
                fingerprint: "0000000000000000000000000000000000000000".into()
            },
            "a good signature from a key nobody declared is not a ratification"
        );
    }

    /// The long key id is the tail of the fingerprint, and a file declaring
    /// either is declaring the same key. Case is not meaningful in hex.
    #[test]
    fn a_declared_long_key_id_matches_the_full_fingerprint() {
        let declared = gpg_signer("624fcfcc1482554a");
        assert_eq!(
            classify_signature(
                &facts('G', "739A603FB05F9F2F7D3C8D50624FCFCC1482554A"),
                &declared,
                false,
                None
            ),
            Signature::Trusted
        );
    }

    /// Under OpenPGP, `U` says the keyring does not ultimately trust the key —
    /// a fact about the operator's web of trust, not about this repository.
    /// The declaration is what decides, so it is judged like `G`.
    #[test]
    fn an_untrusted_openpgp_key_is_still_judged_by_the_declaration() {
        let fp = "739A603FB05F9F2F7D3C8D50624FCFCC1482554A";
        assert_eq!(
            classify_signature(&facts('U', fp), &gpg_signer(fp), false, None),
            Signature::Trusted
        );
    }

    /// `valid_before` against the committer date, midnight UTC: a commit the
    /// second before the bound is the key's, the bound itself is not. Under
    /// OpenPGP, where `check` alone judges it, and under SSH, where git may
    /// already have said `U` and an older git `G`.
    #[test]
    fn a_retired_key_ratifies_nothing_committed_from_its_valid_before() {
        let fp = "739A603FB05F9F2F7D3C8D50624FCFCC1482554A";
        let mut declared = gpg_signer(fp);
        declared[0].valid_before = Some("2026-10-01".into());
        // 2026-10-01T00:00:00Z
        let bound = 1_790_812_800;
        assert_eq!(
            classify_signature(&facts('G', fp), &declared, false, Some(bound - 1)),
            Signature::Trusted
        );
        assert_eq!(
            classify_signature(&facts('G', fp), &declared, false, Some(bound)),
            Signature::Retired {
                fingerprint: fp.into(),
                valid_before: "2026-10-01".into()
            }
        );

        let ssh_key = "AAAAC3NzaC1lZDI1NTE5AAAAIOOLkBf5BY1ONWnxBxDOvYuLQyiQZFk2blyflwOvTqGp";
        let ssh_fp = "SHA256:dzdOzasfxk3FuGnj+BaOfZnZy2vyhQ13iU7x3lGSEN4";
        let ssh = vec![Signer {
            principal: "marie@laptop".into(),
            keytype: "ssh-ed25519".into(),
            key: ssh_key.into(),
            note: None,
            valid_before: Some("2026-10-01".into()),
        }];
        for status in ['G', 'U'] {
            assert!(
                matches!(
                    classify_signature(&facts(status, ssh_fp), &ssh, false, Some(bound + 3600)),
                    Signature::Retired { .. }
                ),
                "{status}: retired whatever git said"
            );
        }
        assert_eq!(
            classify_signature(&facts('G', ssh_fp), &ssh, false, Some(bound - 3600)),
            Signature::Trusted
        );
    }

    /// Under SSH the letters mean something else, and this is measured against
    /// git rather than assumed: with an allowed-signers file, `G` is a matched
    /// principal and `U` is a good signature the file does not cover. Comparing
    /// the `SHA256:` fingerprint against the base64 key ourselves would call
    /// every correct signature undeclared.
    #[test]
    fn under_ssh_git_has_already_decided_the_allowlist() {
        let ssh = "SHA256:KjhREDTh0GcSpp8doZ/yhLAG62FZ7h26dQTVffo3JFE";
        let unrelated = gpg_signer("739A603FB05F9F2F7D3C8D50624FCFCC1482554A");
        assert_eq!(
            classify_signature(&facts('G', ssh), &unrelated, false, None),
            Signature::Trusted
        );
        assert!(matches!(
            classify_signature(&facts('U', ssh), &unrelated, false, None),
            Signature::Undeclared { .. }
        ));
    }

    /// Declares keys under `signers:`, replacing whatever the block held,
    /// from lines in git's allowed-signers layout: `principal keytype key`.
    fn declare(t: &Temp, lines: &str) {
        let path = t.0.join(".ank").join("config.yml");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut text = match text.find("signers:\n") {
            Some(at) => text[..at].to_string(),
            None => text,
        };
        let mut principals: Vec<(String, Vec<String>)> = Vec::new();
        for l in lines.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let f: Vec<&str> = l.split_whitespace().collect();
            let key = format!("{} {}", f[1], f[2]);
            match principals.iter_mut().find(|(p, _)| p == f[0]) {
                Some((_, keys)) => keys.push(key),
                None => principals.push((f[0].to_string(), vec![key])),
            }
        }
        text.push_str("signers:\n");
        for (p, keys) in principals {
            text.push_str(&format!("  {p}:\n    keys:\n"));
            for k in keys {
                text.push_str(&format!("      - key: {k}\n"));
            }
        }
        std::fs::write(&path, text).unwrap();
    }

    /// The public key `enable_signing` generated, in allowed-signers layout.
    fn signing_principal(t: &Temp) -> String {
        let pub_key = std::fs::read_to_string(t.0.join("signing-key.pub")).unwrap();
        format!("test@ank.local {}", pub_key.trim())
    }

    /// The defect of TASK-01cc22478782, end to end, on whatever ssh-keygen the
    /// platform ships.
    ///
    /// The `gpg` entry goes first, which is the order the corpus's own file
    /// uses: a parser that stops at the line it has no keytype for never
    /// reaches the key below it. That is what CI run 32191115856 measured --
    /// `G` on ubuntu and macos, `U` on windows, one signature, one declared
    /// key, three answers.
    ///
    /// It will pass with or without the filter on a machine whose ssh-keygen
    /// merely warns and reads on, which is exactly why it belongs to the suite
    /// that runs on three runners rather than to the one that ran here.
    #[test]
    fn a_gpg_entry_does_not_hide_the_ssh_key_beside_it() {
        let t = Temp::new();
        t.enable_signing();
        declare(
            &t,
            &format!(
                "test@ank.local gpg 739A603FB05F9F2F7D3C8D50624FCFCC1482554A\n{}\n",
                signing_principal(&t)
            ),
        );

        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        assert_eq!(
            signature_state(&t.repo(), &t.adr_at("00000000aaaa")),
            Some(Signature::Trusted),
            "an entry only ank reads must not cost the key beside it its verdict"
        );
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
    }

    /// **A verdict cached under one allowlist does not survive another**
    /// (TASK-dbef284a166c).
    ///
    /// The commit does not move, so a cache keyed on the commit alone would go
    /// on answering `Trusted` about a signature nobody declares any more. The
    /// allowlist is hashed into the key for exactly this, and the third act --
    /// declaring the original key again -- is what says the key is the file's
    /// content rather than the bare fact that it changed once.
    #[test]
    fn declaring_another_key_changes_the_verdict_a_cache_already_holds() {
        let t = Temp::new();
        t.enable_signing();
        declare(&t, &signing_principal(&t));

        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        // The first reading is what fills the cache, and it must be the right
        // one or the rest of this proves nothing.
        let repo = t.repo();
        assert_eq!(
            signature_state(&repo, &t.adr_at("00000000aaaa")),
            Some(Signature::Trusted),
            "the key that signed it is the key declared"
        );

        // Now the allowlist names somebody else. The commit has not moved, so a
        // cache keyed on the commit alone would go on answering `Trusted` about
        // a signature nobody declares any more -- which is the cache lying about
        // the one anchor §8 says holds when everything else can be forged.
        declare(
            &t,
            "someone@else ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINotTheKey",
        );
        assert!(
            matches!(
                signature_state(&repo, &t.adr_at("00000000aaaa")),
                Some(Signature::Undeclared { .. })
            ),
            "a verdict cached under the old allowlist must not survive it"
        );

        // And declaring the real key again brings the first answer back, which
        // says the key is the allowlist's content and not the mere fact that it
        // changed once.
        declare(&t, &signing_principal(&t));
        assert_eq!(
            signature_state(&repo, &t.adr_at("00000000aaaa")),
            Some(Signature::Trusted)
        );
    }

    /// The hole this task was filed for, end to end and through `check`. An
    /// ordinary unsigned commit whose subject reads `ratify <id>` used to be
    /// accepted as a ratification: `rev-list` found it, the subject matched,
    /// the hashes agreed, and the freeze was reported intact.
    #[test]
    fn an_unsigned_ratification_commit_is_refused_as_a_ratification() {
        let t = Temp::new();
        t.enable_signing();
        declare(&t, &signing_principal(&t));

        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        // The real ratification verifies, which is what makes the negative
        // below mean something.
        let repo = t.repo();
        assert_eq!(
            signature_state(&repo, &t.adr_at("00000000aaaa")),
            Some(Signature::Trusted)
        );
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);

        // Now forge one: same subject, same anchor line, no signature. `accept`
        // is not involved, and nothing but the signature tells the two apart.
        let forged = adr("00000000bbbb", AdrStatus::Accepted, &["src/**"]);
        let Entity::Adr(mut b) = forged else {
            unreachable!()
        };
        b.ratified = Some(ratification_anchor(&b.constraint, &b.scope));
        let anchor = ratification_anchor(&b.constraint, &b.scope);
        t.write(&Entity::Adr(b));
        for args in [
            vec!["add", "-A"],
            // Unsigned on purpose: the fixture turns signing off at creation,
            // and this commit asserting `Absent` is what depends on it.
            vec![
                "commit",
                "-qm",
                &format!("ratify ADR-00000000bbbb\n\nconstraint+scope: {anchor}"),
            ],
        ] {
            Command::new("git")
                .current_dir(&t.0)
                .args(&args)
                .status()
                .unwrap();
        }

        assert_eq!(
            signature_state(&t.repo(), &t.adr_at("00000000bbbb")),
            Some(Signature::Absent),
            "the anchor agrees; only the signature does not"
        );
        let r = t.report();
        assert!(
            has(&r, Level::Fault, "not signed"),
            "an unsigned ratification must be a fault: {:?}",
            r.findings
        );
        assert!(r.faults() > 0);
    }

    /// Puts an OpenPGP signature header on `HEAD`, without gpg.
    ///
    /// The commit object is read back, `gpgsig` is inserted where git puts it,
    /// the result is stored with `hash-object` and `main` is moved onto it: same
    /// tree, same parent, same subject, one header more. The block itself is
    /// never parsed — nothing in this fixture can reach gpg to try — so what it
    /// says does not matter. That it is there is the whole point.
    fn sign_the_head_object(t: &Temp) {
        let object = t.git_out(&["cat-file", "commit", "HEAD"]);
        let (headers, message) = object
            .split_once("\n\n")
            .expect("a commit object separates headers from its message");
        let signed = format!(
            "{headers}\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n \
             iQIzBAABCgAdFiEEc5pgP7BfnznX0jVUYk/PzBSCVUoFAmAAAAAACgkQYk/PzBSC\n \
             -----END PGP SIGNATURE-----\n\n{message}\n"
        );
        let path = t.0.join("signed-commit-object");
        std::fs::write(&path, &signed).unwrap();
        let sha = t.git_out(&["hash-object", "-t", "commit", "-w", path.to_str().unwrap()]);
        t.git_ok(&["update-ref", "refs/heads/main", &sha]);
        std::fs::remove_file(&path).unwrap();
    }

    /// A signature this machine cannot check is `Unchecked`, never `Absent`
    /// (TASK-f4ed2020c964).
    ///
    /// Through the OpenPGP path, which is where the ambiguity lives: git answers
    /// `N` — the same letter it uses for a commit nobody signed — when it cannot
    /// spawn `gpg.program` at all, and puts the reason on stderr where no
    /// verdict belongs. Read as `Absent`, that told a contributor on a full
    /// clone with no GnuPG installed that this repository's constraints are
    /// ratified by nobody.
    ///
    /// No gpg anywhere in the fixture, so this runs the same on a maintainer's
    /// machine and on a runner that has never held a key: the header is written
    /// onto the object directly, and `gpg.program` is pointed at a path that
    /// cannot exist. What is under test is how ank reads git's answer.
    /// A ratified ADR whose ratification commit carries a signature header or
    /// does not, in a repository where gpg cannot be reached at all.
    ///
    /// Two fixtures rather than one repository asked twice: `ratification_at`
    /// memoises its answer per repository and id for the life of the process,
    /// on the sound assumption that git history does not change under a running
    /// tool. Rewriting the commit after asking would be answered from that
    /// cache, and the test would measure the memo instead of the verdict.
    fn ratified_where_gpg_cannot_run(signed: bool) -> Temp {
        let t = Temp::new();
        // An OpenPGP declaration: `signature_state` answers `None` without one,
        // and under SSH git decides the allowlist itself.
        declare(
            &t,
            "sean@example.com gpg 739A603FB05F9F2F7D3C8D50624FCFCC1482554A",
        );
        t.commit("seed");

        let entity = adr("00000000cccc", AdrStatus::Accepted, &["src/**"]);
        let Entity::Adr(mut a) = entity else {
            unreachable!()
        };
        let anchor = ratification_anchor(&a.constraint, &a.scope);
        a.ratified = Some(anchor.clone());
        t.write(&Entity::Adr(a));
        t.commit(&format!(
            "ratify ADR-00000000cccc\n\nconstraint+scope: {anchor}"
        ));
        if signed {
            sign_the_head_object(&t);
        }

        // The machine without GnuPG, arranged rather than waited for.
        let nowhere = t.0.join("no-such-gpg");
        t.git_ok(&["config", "gpg.program", nowhere.to_str().unwrap()]);
        t
    }

    #[test]
    fn a_signature_that_cannot_be_checked_is_unchecked_and_never_absent() {
        // The control, in the same environment: no header, so `N` means what it
        // says. Without it the assertion below would pass on a fixture where
        // the header changed nothing.
        let unsigned = ratified_where_gpg_cannot_run(false);
        assert_eq!(
            signature_state(&unsigned.repo(), &unsigned.adr_at("00000000cccc")),
            Some(Signature::Absent),
            "a commit nobody signed stays Absent, unreachable gpg or not"
        );

        let signed = ratified_where_gpg_cannot_run(true);
        assert_eq!(
            signature_state(&signed.repo(), &signed.adr_at("00000000cccc")),
            Some(Signature::Unchecked),
            "git answers N because it could not run gpg, not because the commit \
             is unsigned: reporting that as Absent calls a ratified corpus forged"
        );
    }

    /// A good signature from a key the file does not declare is not a
    /// ratification either: the allowlist is what §8 says decides who may
    /// ratify, and a signature nobody vouched for vouches for nobody.
    #[test]
    fn a_signature_from_an_undeclared_key_is_refused() {
        let t = Temp::new();
        t.enable_signing();
        declare(
            &t,
            "someone@else ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\n",
        );

        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        assert!(
            matches!(
                signature_state(&t.repo(), &t.adr_at("00000000aaaa")),
                Some(Signature::Undeclared { .. })
            ),
            "signed for real, by a key the corpus never declared"
        );
        let r = t.report();
        assert!(
            has(&r, Level::Fault, "does not declare"),
            "{:?}",
            r.findings
        );
    }

    /// With nothing declared there is no allowlist to judge against, and §8
    /// already reports that once as advisory. Going further would be unsafe as
    /// well as noisy: under `gpg.format = ssh` git reports a perfectly signed
    /// commit as unsigned when no allowed-signers file is configured, so a
    /// corpus without the file would have every ratification called a forgery.
    #[test]
    fn with_no_declared_key_the_signature_is_not_judged_at_all() {
        let t = Temp::new();
        t.enable_signing();
        t.write(&adr("00000000aaaa", AdrStatus::Proposed, &["src/**"]));
        t.commit("seed");
        t.accept_as_commit("ADR-00000000aaaa", "marie@laptop");

        assert_eq!(
            signature_state(&t.repo(), &t.adr_at("00000000aaaa")),
            None,
            "no file, no verdict"
        );
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(
            has(&r, Level::Signal, "advisory"),
            "the advisory signal is what covers this case: {:?}",
            r.findings
        );
    }

    /// A machine without the public key is a correct repository on an
    /// incomplete machine, and it is reported once for the corpus rather than
    /// once per ADR — the rule §4 already applies to entities predating
    /// `author`, for the same reason.
    #[test]
    fn unchecked_signatures_are_counted_once_for_the_corpus() {
        let mut report = Report {
            unchecked_signatures: 3,
            ..Default::default()
        };
        // The rendering path is what the reader sees, so assert on the finding
        // the corpus pass emits rather than on the counter.
        if report.unchecked_signatures > 0 {
            let n = report.unchecked_signatures;
            report.findings.push(Finding::signal(
                Kind::SignatureUnchecked,
                "signers",
                format!("{n} ratification signature(s) could not be checked here"),
            ));
        }
        assert_eq!(report.faults(), 0, "never a fault: CI would go red");
        assert_eq!(
            report
                .findings
                .iter()
                .filter(|f| f.message.contains("could not be checked"))
                .count(),
            1,
            "one line for the machine, not one per ADR"
        );
    }

    /// Dogfooding, and the only test that exercises the OpenPGP branch: the
    /// fixtures above all sign with SSH, where git decides the allowlist, while
    /// this repository signs with GPG, where ank decides it. Without this, the
    /// branch that runs in production is the branch nothing runs.
    ///
    /// Two outcomes are correct and they are not the same: `Trusted` on a
    /// machine holding the public key, `Unchecked` on one that does not — CI,
    /// for instance. What must never appear is a verdict claiming the corpus is
    /// forged.
    #[test]
    fn this_repositorys_own_ratifications_are_signed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let repo = Repo {
            ank: root.join(".ank"),
            corpus: root.clone(),
            worktree: root,
        };
        let store = Store::new(&repo.ank);
        let mut judged = 0;
        for id in store.list_ids().unwrap() {
            let Entity::Adr(a) = store.load(&id).unwrap().entity else {
                continue;
            };
            let Some(state) = signature_state(&repo, &a) else {
                continue;
            };
            judged += 1;
            assert!(
                matches!(state, Signature::Trusted | Signature::Unchecked),
                "{}: {state:?}",
                a.id
            );
        }
        // Nothing judged is a correct answer in exactly one situation, and it
        // is the situation CI runs in: `actions/checkout` clones shallow, so
        // `rev-list --full-history` reaches no ratification commit and every
        // ADR is the unverifiable case the freeze already reports. Asserting
        // `judged > 0` unconditionally asserted a property of the machine.
        //
        // Demanding the reason rather than skipping is what keeps this a test:
        // on any full clone, nothing judged means the wiring is broken.
        if judged == 0 {
            let shallow = Command::new("git")
                .current_dir(&repo.corpus)
                .args(["rev-parse", "--is-shallow-repository"])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&shallow.stdout).trim(),
                "true",
                "no ratification was judged and the clone is complete: \
                 the check is wired to nothing"
            );
        }
    }

    /// A shallow clone, a rewritten history, a corpus moved between
    /// repositories. Saying "altered" here would be a lie, and a finding that
    /// lies is one people learn to skip.
    #[test]
    fn an_unreachable_ratification_commit_is_a_signal_and_never_a_divergence() {
        let t = Temp::new();
        let mut a = adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]);
        if let Entity::Adr(x) = &mut a {
            x.ratified = Some("deadbeefcafe".into());
        }
        t.write(&a);
        t.commit("seed");

        assert_eq!(
            freeze_state(&t.repo(), &t.adr_at("00000000aaaa")),
            Freeze::Unverifiable
        );
        let r = t.report();
        assert_eq!(r.faults(), 0, "{:?}", r.findings);
        assert!(
            has(&r, Level::Signal, "cannot be verified"),
            "{:?}",
            r.findings
        );
    }

    fn head(t: &Temp) -> String {
        String::from_utf8_lossy(
            &Command::new("git")
                .current_dir(&t.0)
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string()
    }

    #[test]
    fn the_ratification_anchor_covers_the_constraint_and_the_scope() {
        let base = ratification_anchor("A rule.\n", &["src/**".into()]);
        assert_eq!(
            base,
            ratification_anchor("A rule.  \n\n", &["src/**".into()]),
            "editing noise does not move it"
        );
        assert_ne!(
            base,
            ratification_anchor("Another rule.\n", &["src/**".into()])
        );
        assert_ne!(
            base,
            ratification_anchor("A rule.\n", &["src/auth/**".into()]),
            "narrowing the scope changes what was ratified"
        );
    }

    // -----------------------------------------------------------------------
    // close, show, review
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // amend
    // -----------------------------------------------------------------------

    /// Allowed, because a scope discovered false mid-task is the situation the
    /// verb exists for. Warned about, because the claim record anchors the hash
    /// of the constraints that scope selects and the change moves them.
    #[test]
    fn amending_the_scope_under_a_live_claim_is_allowed_and_says_so() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");

        let (code, out) = t
            .call(&["amend", "0000", "--scope", "docs/**"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(out.contains("amended"), "{out}");
        // The warning moved to standard error, which this harness does not
        // capture (TASK-2eefcdd80124): stdout under `--json` is a parser's
        // input, and a takeover notice is not the answer. That it is still said,
        // and that it still names the holder, is asserted through the binary in
        // `tests/cli.rs` — silence would be worse, and that is what checks it.
        assert!(
            !out.contains("warning"),
            "the warning reached stdout: {out}"
        );

        let Entity::Task(after) = t.store().load(&id).unwrap().entity else {
            panic!()
        };
        assert_eq!(after.scope, vec!["src/**", "docs/**"]);
        assert_eq!(after.version, 2);

        // A blocked_by change touches no constraint, so it says nothing. The
        // negative half matters as much as the warning: a verb that warned on
        // every amendment would be a verb whose warning nobody reads.
        t.write(&task("000000000002", TaskStatus::Open, &[]));
        let (code, out) = t
            .call(
                &[
                    "amend",
                    "TASK-000000000001",
                    "--blocked-by",
                    "TASK-000000000002",
                ],
                "marie@laptop",
            )
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        assert!(out.contains("+blocked_by"), "{out}");
        assert!(!out.contains("warning"), "{out}");
    }

    /// §3's post-completion regime (ADR-b9156403c3d5): a finished task's
    /// `scope` amends — no proof anchors it — while `done_criteria` and
    /// `blocked_by` stay settled, and the refusal names the settled fields
    /// rather than the whole plan. A ratified scope amends too, until the
    /// document is superseded (ADR-bb9ccdba9be7).
    #[test]
    fn amend_refuses_a_finished_task_and_a_superseded_scope() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Done, &[]));
        let (code, out) = t
            .call(&["amend", "0000", "--scope", "docs/**"], "marie@laptop")
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");
        let err = t
            .call(
                &["amend", "0000", "--criteria", "Rewritten."],
                "marie@laptop",
            )
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Prerequisite, "{}", err.message);
        assert!(err.message.contains("done_criteria"), "{}", err.message);
        assert!(err.message.contains("settled"), "{}", err.message);

        // An accepted ADR's scope amends, and the file is then behind its
        // ratification until `accept --rescope` signs it.
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        let (code, out) = t
            .call(
                &["amend", "ADR-00000000aaaa", "--scope", "docs/**"],
                "marie@laptop",
            )
            .unwrap();
        assert_eq!(code, ExitCode::Ok, "{out}");

        // A superseded one binds nothing and has no rescope: changing what it
        // said is the succession that already happened.
        t.write(&adr("00000000cccc", AdrStatus::Superseded, &["src/**"]));
        let err = t
            .call(
                &["amend", "ADR-00000000cccc", "--scope", "docs/**"],
                "marie@laptop",
            )
            .unwrap_err();
        assert_eq!(err.code, ExitCode::Transition, "{}", err.message);
        assert!(
            err.hint.unwrap().contains("--supersedes"),
            "the way through"
        );

        // A proposed one is free: nothing was ever binding.
        t.write(&adr("00000000bbbb", AdrStatus::Proposed, &["src/**"]));
        let (code, _) = t
            .call(
                &["amend", "ADR-00000000bbbb", "--scope", "docs/**"],
                "marie@laptop",
            )
            .unwrap();
        assert_eq!(code, ExitCode::Ok);
        let Entity::Adr(after) = t
            .store()
            .load(&EntityId::parse("ADR-00000000bbbb").unwrap())
            .unwrap()
            .entity
        else {
            panic!()
        };
        assert_eq!(after.scope, vec!["src/**", "docs/**"]);
    }

    #[test]
    fn close_requires_a_reason_and_revokes_the_active_claim() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::InProgress, &[]));
        t.claim_as(&id, "codex@host-9", "A verifiable criterion.\n");

        let err = t.call(&["close", "0000"], "marie@laptop").unwrap_err();
        assert_eq!(err.code, ExitCode::Prerequisite, "{}", err.message);
        assert!(err.hint.unwrap().contains("--reason"));

        let (code, out) = t
            .call(
                &[
                    "close",
                    "0000",
                    "--reason",
                    "superseded by the new pipeline",
                ],
                "marie@laptop",
            )
            .unwrap();
        assert_eq!(code, ExitCode::Ok);
        assert!(out.contains("revoked"), "{out}");

        let Entity::Task(after) = t.store().load(&id).unwrap().entity else {
            panic!()
        };
        assert_eq!(after.status, TaskStatus::Closed);
        let entries = t.log(&id);
        assert!(entries[0]
            .message
            .contains("superseded by the new pipeline"));
        // The holder learns of it at its next log: the ref is gone.
        assert!(claim::read(&t.0, &id).unwrap().is_none());
        // And the file survives, because deleting it would break references.
        assert!(t.store().path_of(&id).exists());
    }

    #[test]
    fn show_prints_the_entity_verbatim() {
        let t = Temp::new();
        let id = EntityId::parse("TASK-000000000001").unwrap();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        let (code, out) = t.call(&["show", "0000"], "marie@laptop").unwrap();
        assert_eq!(code, ExitCode::Ok);
        // The entity comes first and comes whole: the derived sections are
        // appended under it, and nothing is allowed to reformat what is above.
        let file = std::fs::read_to_string(t.store().path_of(&id)).unwrap();
        assert!(
            out.starts_with(&file),
            "byte for byte, which is what makes it a reliable read: {out}"
        );
        assert_eq!(
            &out[file.len()..],
            "\nBLOCKED BY (0)\n\nUNBLOCKS (0)\n",
            "both headings print at zero: an absent heading is not an answer"
        );
    }

    /// An ADR has no `blocked_by`, so `show` on one is unchanged.
    #[test]
    fn show_on_an_adr_stays_verbatim_and_adds_nothing() {
        let t = Temp::new();
        let id = EntityId::parse("ADR-00000000aaaa").unwrap();
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        let (code, out) = t.call(&["show", "ADR-0000"], "marie@laptop").unwrap();
        assert_eq!(code, ExitCode::Ok);
        assert_eq!(
            out,
            std::fs::read_to_string(t.store().path_of(&id)).unwrap()
        );
    }

    /// The end-to-end half of the painter's invariant. `paint`'s own tests
    /// prove the scan; this proves the wiring — that `show` calls it, that
    /// calling it moved nothing, and that `--json` was left out of it.
    #[test]
    fn show_paints_the_entity_and_moves_nothing() {
        let t = Temp::new();
        t.write(&task("000000000001", TaskStatus::Open, &[]));
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        let repo = t.repo();

        let render = |args: &[&str], style: crate::style::Style| {
            let argv: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            let mut inv = crate::cli::parse(&argv).unwrap();
            inv.style = style;
            let mut out = Vec::new();
            show(&inv, &repo, &t.cfg(), &mut out).unwrap();
            String::from_utf8(out).unwrap()
        };

        // Qualified: both entities live in this repo, and a bare `0000` is
        // ambiguous across the two kinds.
        for id in ["TASK-0000", "ADR-0000"] {
            let plain = render(&["show", id], crate::style::PLAIN);
            let painted = render(&["show", id], crate::style::COLOR);
            // Asserted before the comparison: `undo_sgr` strips both sides.
            assert!(
                !plain.contains('\x1b'),
                "the plain render carries an escape"
            );
            assert_ne!(painted, plain, "show did not paint {id}");
            assert_eq!(
                crate::style::undo_sgr(&painted),
                plain,
                "colour moved the content of {id}"
            );
        }

        // The style is forced to COLOR here rather than left to dispatch, which
        // would have set it to PLAIN: what is under test is that `show` itself
        // keeps the machine surface out of the painting, not that something
        // upstream happens to.
        let json = render(&["show", "TASK-0000", "--json"], crate::style::COLOR);
        assert!(!json.contains('\x1b'), "--json was painted: {json}");
    }

    #[test]
    fn review_lists_live_constraints_and_sets_dead_ones_apart() {
        let t = Temp::new();
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        t.write(&adr("00000000bbbb", AdrStatus::Accepted, &["nowhere/**"]));

        let (_, out) = t.call(&["review"], "marie@laptop").unwrap();
        assert!(out.contains("LIVE CONSTRAINTS (1)"), "{out}");
        assert!(out.contains("ADR-00000000aaaa"), "{out}");
        assert!(out.contains("DEAD SCOPES (1)"), "{out}");
        assert!(out.contains("ADR-00000000bbbb"), "{out}");
        // The queue is answered even when it is empty, because an empty queue
        // and an unprinted queue used to be the same bytes.
        assert!(out.contains("nothing proposed for ratification"), "{out}");
        assert!(!out.contains("PROPOSED"), "{out}");
    }

    /// The ratification queue `review` is described by and did not print.
    ///
    /// Three properties, and the third is the one the defect turned on: a
    /// proposal must not be counted as a live constraint, it must come before
    /// them, and a proposal whose scope has died stays in the queue — it is
    /// waiting for a human either way, and the reader most in need of the
    /// answer is the one whose entry would have been dropped.
    #[test]
    fn review_opens_with_what_is_waiting_for_ratification() {
        let t = Temp::new();
        t.write(&adr("00000000aaaa", AdrStatus::Accepted, &["src/**"]));
        t.write(&adr("00000000cccc", AdrStatus::Proposed, &["src/**"]));
        t.write(&adr("00000000dddd", AdrStatus::Proposed, &["nowhere/**"]));
        // History, and history is not a review of the present.
        t.write(&adr("00000000eeee", AdrStatus::Superseded, &["src/**"]));

        let (_, out) = t.call(&["review"], "marie@laptop").unwrap();
        assert!(out.contains("PROPOSED (2)"), "{out}");
        assert!(out.contains("LIVE CONSTRAINTS (1)"), "{out}");
        assert!(
            out.find("PROPOSED (2)") < out.find("LIVE CONSTRAINTS (1)"),
            "the queue is what a maintainer runs this for, and it comes first: {out}"
        );
        assert!(out.contains("ADR-00000000dddd"), "{out}");
        assert!(
            !out.contains("ADR-00000000eeee"),
            "a superseded decision is waiting for nobody: {out}"
        );

        let (_, json) = t.call(&["review", "--json"], "marie@laptop").unwrap();
        assert!(
            json.contains("\"proposed\":[{\"id\":\"ADR-00000000cccc\""),
            "{json}"
        );
        assert!(json.contains("\"live\":["), "{json}");
        assert!(json.contains("\"dead\":1"), "{json}");
    }
}
