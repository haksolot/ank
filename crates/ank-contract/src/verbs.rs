//! The verb table: what the surface is, declared once (ADR-6fd69efb629c).
//!
//! [`COMMANDS`] is the single source of truth for the verbs, their flags, their
//! groups, their notes and the states they refuse on. `ank-cli` parses against
//! it, dispatches from it and renders `help` out of it; `ank help --json` is
//! that table serialised. Nothing here knows what a verb *does*.
//!
//! **The order is the specification's, and it is load-bearing**, which is why
//! this is a `const` slice and not a map: §4 puts the loop first, and a
//! container that sorted its own contents would erase what §4 says by holding
//! it.
//!
//! Moved here from `ank-cli` whole, so that the surface no surface may
//! contradict is a thing they consume rather than a thing each of them keeps a
//! copy of (TASK-0549e0f960ef).

use crate::exit::ExitCode;
use crate::renews::Renews;
use crate::shape::{f, one, opt, when, Field, Shape, Type};
use crate::writes::Writes;

// ---------------------------------------------------------------------------
// The documents the verbs return (ADR-6fd69efb629c)
// ---------------------------------------------------------------------------
//
// Named above the table rather than inlined into it: several are shared by two
// verbs, and a `CommandSpec` whose `output` ran to twenty lines would bury the
// twelve fields that say what the verb *is*.
//
// The `contract` field is on every document and is on none of these lists. It
// is added by the rendering, because it is universal by construction —
// `Obj::document` seeds it — and repeating it twenty-two times would invite the
// one copy that gets it wrong.

/// A row of `blocked_by` or `unblocks`. `status` and `title` are null where the
/// reference resolves to nothing: `show` still prints the edge it could not
/// resolve, because a shorter list is a wrong answer to "what blocks this".
const EDGE: &[Field] = &[
    f("id", Type::Str),
    f("short", Type::Str),
    opt("status", Type::Str),
    opt("title", Type::Str),
];

/// A proof recorded on a ref rather than in the file (§7, ADR-4934).
const DETACHED_PROOF: &[Field] = &[
    f("type", Type::Str),
    f("ref", Type::Str),
    f("by", Type::Str),
    f("at", Type::Str),
];

/// A log entry. `id` is null for an entry read out of the previous layout,
/// which has no entity of its own.
const LOG_ENTRY: &[Field] = &[
    opt("id", Type::Str),
    f("timestamp", Type::Str),
    f("who", Type::Str),
    f("message", Type::Str),
    // Absent on the work trace, which is what an entry is unless it says
    // otherwise (ADR-52bb0da2023a). Present, it names what the entry records.
    opt("records", Type::Str),
];

/// `new --json`: the entity written, and what finished tasks declared beside
/// the scope it was given (TASK-cc8bdc66a2ec). `scope_hint` is empty rather
/// than absent on an ADR, a spec, and a scope no finished task declares,
/// because a document keeps its keys. `of` is how many finished tasks declare
/// the scope given, `count` how many of them also declare `path`.
const NEW_OUT: &[Field] = &[
    f("id", Type::Str),
    f("kind", Type::Str),
    f("created", Type::Str),
    f(
        "scope_hint",
        Type::Array(&[
            f("path", Type::Str),
            f("count", Type::Num),
            f("of", Type::Num),
        ]),
    ),
];

/// `skills --json`: the catalogue, and the rate per sibling when a corpus
/// answered (ADR-a8f9c603a0e7). `counted` is false outside a corpus, where
/// `methods` is empty rather than absent, because a document keeps its keys.
const SKILLS_OUT: &[Field] = &[
    f(
        "skills",
        Type::Array(&[
            f("name", Type::Str),
            f("revision", Type::Str),
            f("description", Type::Str),
        ]),
    ),
    f("counted", Type::Bool),
    f(
        "methods",
        Type::Array(&[
            f("name", Type::Str),
            f("designated", Type::Num),
            f("fired", Type::Num),
            f("undesignated", Type::Num),
        ]),
    ),
];

/// `skills <name> --json`: one skill whole, as the binary prints it
/// (ADR-cfc74e53a744). `body` is what `ank skills <name>` prints, the contract
/// completed with help's lines where it lists verbs.
const SKILL_OUT: &[Field] = &[
    f("name", Type::Str),
    f("revision", Type::Str),
    f("description", Type::Str),
    f("body", Type::Str),
];

/// `update --check --json`: the running version, the latest release, and
/// whether the second is above the first (ADR-35a57bfe4cde). `latest` is null
/// when the repository holds no tag of the release form, and `newer` is then
/// false: nothing published is above anything.
const UPDATE_CHECK_OUT: &[Field] = &[
    f("current", Type::Str),
    opt("latest", Type::Str),
    f("newer", Type::Bool),
];

/// `hooks install --json` and `hooks remove --json`: the agent, the file the
/// entries live in, the events whose entry this run added or took out, and
/// whether it moved a byte (ADR-43cbb20dcbf1). A second install and a remove
/// with nothing to take out answer `events: []` and `changed: false`.
const HOOKS_OUT: &[Field] = &[
    f("agent", Type::Str),
    f("settings", Type::Str),
    f("events", Type::Strings),
    f("changed", Type::Bool),
];

/// `hooks status --json`: every agent `install` knows, whether its entries are
/// in that agent's settings, the binary they call and whether it is the one
/// answering; then the corpus in force, `null` outside one, and each guard as
/// it declares it and as it runs once `ANK_GUARD_*` is applied
/// (ADR-67f7abf3657e, ADR-43cbb20dcbf1). `guards` is empty outside a corpus.
const HOOKS_STATUS_OUT: &[Field] = &[
    f(
        "agents",
        Type::Array(&[
            f("agent", Type::Str),
            f("settings", Type::Str),
            f("installed", Type::Bool),
            f("events", Type::Strings),
            opt("binary", Type::Str),
            f("current", Type::Bool),
        ]),
    ),
    opt("corpus", Type::Str),
    f(
        "guards",
        Type::Array(&[
            f("key", Type::Str),
            f("declared", Type::Str),
            f("in_force", Type::Str),
            f("variable", Type::Str),
            opt("set", Type::Str),
            opt("ignored", Type::Str),
        ]),
    ),
];

/// The opening frame of the reader, as data (§4, ADR-8bd76e8d7c4e).
///
/// `tui` draws a screen and, under `--json`, answers what that screen holds:
/// the corpus it opened, who holds what, and the rows the list carries. It is
/// the reader's own answer rather than a passthrough of the four verbs it runs,
/// which is why it has a shape of its own here.
const TUI_OUT: &[Field] = &[
    f("corpus", Type::Str),
    f("branch", Type::Str),
    f("default_branch", Type::Str),
    f("identity", Type::Str),
    f("total", Type::Num),
    f("shown", Type::Num),
    f(
        "claims",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("holder", Type::Str),
            f("expires", Type::Str),
            f("mine", Type::Bool),
        ]),
    ),
    f(
        "entities",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("kind", Type::Str),
            f("status", Type::Str),
            f("title", Type::Str),
        ]),
    ),
];

/// `context --since`: what moved since the holder's last work on the task it
/// holds (ADR-894d4bfbf9bd). Every row is an id and the instant that named it,
/// and never the content, which is what `show` answers.
const CONTEXT_SINCE_OUT: &[Field] = &[
    f("head", Type::Str),
    f("since", Type::Str),
    f(
        "entities",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("kind", Type::Str),
        ]),
    ),
    f(
        "claims",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("holder", Type::Str),
            f("claimed", Type::Str),
        ]),
    ),
    f(
        "completions",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("identity", Type::Str),
            f("completed", Type::Str),
        ]),
    ),
    f("warnings", Type::Strings),
];

/// `recall --json`: every row the fused ranking holds up to `--limit`, whatever
/// the budget, and the plane it belongs to said twice, once on the document and
/// once on every row (ADR-62243a3a8ab5): nothing in it binds, and `context` is
/// what does. `rank` is the row's place after fusion, `score` the fused value it
/// was ordered by, an integer sum of 10^12 / (60 + rank in a formulation).
/// `served` lists, apart and unranked, the ADRs `context` already serves the
/// caller's held claim, and is empty with no claim held.
///
/// A row whose query found only superseded documents is the accepted head of
/// their succession, and `retired` names the documents found, empty on every
/// other row. `related` lists, apart and unranked, the entities one written
/// link away from the first five rows that are none of the rows: ordered by
/// `cards`, how many rows name them, then by identifier, each `links` entry
/// naming the row it hangs from, the kind of link (supersedes, amends,
/// blocked_by, about, references, cites) and its `direction`, `out` when the
/// row wrote it and `in` when the related entity did (TASK-8f92c1fc9a86).
const RECALL_ROW: &[Field] = &[
    f("id", Type::Str),
    opt("peer", Type::Str),
    f("kind", Type::Str),
    f("status", Type::Str),
    f("title", Type::Str),
    f("rank", Type::Num),
    f("score", Type::Num),
    f("binding", Type::Bool),
    f(
        "found_by",
        Type::Array(&[f("formulation", Type::Num), f("rank", Type::Num)]),
    ),
    f(
        "matched",
        Type::Array(&[f("term", Type::Str), f("columns", Type::Strings)]),
    ),
    f("excerpt", Type::Str),
    f("retired", Type::Strings),
];

const RECALL_OUT: &[Field] = &[
    f("plane", Type::Str),
    f("binding", Type::Bool),
    opt("corpus", Type::Str),
    f(
        "formulations",
        Type::Array(&[f("text", Type::Str), f("terms", Type::Strings)]),
    ),
    f("total", Type::Num),
    f("shown", Type::Num),
    f("results", Type::Array(RECALL_ROW)),
    f(
        "served",
        Type::Array(&[
            f("id", Type::Str),
            f("kind", Type::Str),
            f("status", Type::Str),
            f("title", Type::Str),
            f("binding", Type::Bool),
        ]),
    ),
    f(
        "related",
        Type::Array(&[
            f("id", Type::Str),
            opt("peer", Type::Str),
            f("kind", Type::Str),
            f("status", Type::Str),
            f("title", Type::Str),
            f("binding", Type::Bool),
            f("cards", Type::Num),
            f(
                "links",
                Type::Array(&[
                    f("card", Type::Str),
                    f("edge", Type::Str),
                    f("direction", Type::Str),
                ]),
            ),
        ]),
    ),
];

/// An entity row as `scope` and `find` render one.
const ROW: &[Field] = &[
    f("id", Type::Str),
    f("kind", Type::Str),
    f("status", Type::Str),
    f("title", Type::Str),
];

const SHOW_TASK: &[Field] = &[
    f("id", Type::Str),
    opt("coordination", Type::Str),
    f("blocked_by", Type::Array(EDGE)),
    f("unblocks", Type::Array(EDGE)),
    f("detached_proofs", Type::Array(DETACHED_PROOF)),
    f("log_total", Type::Num),
    f("log_shown", Type::Num),
    f("log", Type::Array(LOG_ENTRY)),
    f("machinery", Type::Array(LOG_ENTRY)),
    f("content", Type::Str),
];

/// `show` over an ADR: both directions of `amends` (ADR-9ee76b578257), present
/// and empty on an ADR with neither, so a consumer never tests for the key.
/// The amended side names every accepted ADR amending it (TASK-5bb91a4cec00).
const SHOW_ADR: &[Field] = &[
    f("id", Type::Str),
    opt("coordination", Type::Str),
    f("amends", Type::Array(EDGE)),
    f("amended_by", Type::Array(EDGE)),
    opt("ratification", Type::Object(RATIFICATION)),
    f("detached_proofs", Type::Array(DETACHED_PROOF)),
    f("log_total", Type::Num),
    f("log_shown", Type::Num),
    f("log", Type::Array(LOG_ENTRY)),
    f("machinery", Type::Array(LOG_ENTRY)),
    f("content", Type::Str),
];

/// Which form carried an ADR's or a spec's anchor (ADR-5e47007a75be): `via`
/// is `ref` or `commit`, and `object` names the tag or the commit. `null`
/// where neither is reachable.
const RATIFICATION: &[Field] = &[
    f("via", Type::Str),
    f("object", Type::Str),
    // The commit a ref's tag names as the anchor it re-anchored, and null
    // for every other ratification.
    opt("reanchored", Type::Str),
];

/// `show` over a spec: a log entry's page and which form carried its anchor.
const SHOW_SPEC: &[Field] = &[
    f("id", Type::Str),
    opt("coordination", Type::Str),
    opt("ratification", Type::Object(RATIFICATION)),
    f("detached_proofs", Type::Array(DETACHED_PROOF)),
    f("log_total", Type::Num),
    f("log_shown", Type::Num),
    f("log", Type::Array(LOG_ENTRY)),
    f("machinery", Type::Array(LOG_ENTRY)),
    f("content", Type::Str),
];

const SHOW_OTHER: &[Field] = &[
    f("id", Type::Str),
    opt("coordination", Type::Str),
    f("detached_proofs", Type::Array(DETACHED_PROOF)),
    f("log_total", Type::Num),
    f("log_shown", Type::Num),
    f("log", Type::Array(LOG_ENTRY)),
    f("machinery", Type::Array(LOG_ENTRY)),
    f("content", Type::Str),
];

/// `show` over two ids or more: each element the one-id document of its kind,
/// without the `contract` the document carries once at its top.
const SHOW_MANY: &[Field] = &[f(
    "entities",
    Type::OneOf(&[
        when("over a task", SHOW_TASK),
        when("over an ADR", SHOW_ADR),
        when("over a spec", SHOW_SPEC),
        when("over a log entry", SHOW_OTHER),
    ]),
)];

const CONTEXT_OUT: &[Field] = &[
    f("mode", Type::Str),
    opt("head", Type::Str),
    opt("criteria", Type::Str),
    // Gained within contract 1, as `status.corpus` was (ADR-6fd69efb629c): the
    // sibling a claimed task designates, null in orientation and on a task
    // designating none (ADR-a8f9c603a0e7).
    opt("method", Type::Str),
    f(
        "constraints",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("constraint", Type::Str),
            opt("home", Type::Str),
            // Gained within contract 1: the accepted ADRs that amend this one
            // in part, empty for a rule nothing amends (ADR-9ee76b578257).
            f("amended_by", Type::Strings),
            // Gained within contract 1: what holds the rule, as `<path>#<symbol>`
            // entries (ADR-25584c56c1a7). Non-empty, the rule is served by its
            // title and `constraint` is the empty string rather than retyped.
            f("enforced_by", Type::Strings),
        ]),
    ),
    f(
        "proposed",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            opt("home", Type::Str),
        ]),
    ),
    f(
        "specs",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
        ]),
    ),
    f(
        "tasks",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("status", Type::Str),
            f("ready", Type::Bool),
            f("unblocks", Type::Num),
            f("state", Type::Str),
        ]),
    ),
    f("log", Type::Strings),
    f("ready", Type::Num),
    f("blocked", Type::Num),
    f("finished_elsewhere", Type::Num),
    f("warnings", Type::Strings),
];

/// `context` under a claim a declared peer binds (ADR-50952ba5e226): the same
/// document, with the peer constraints in a key of their own after the local
/// ones, each peer named with the commit of its default branch that was read.
/// A second document and not a key that is always there, as for `--peers`: a
/// caller under a claim no peer reaches sees exactly the bytes it saw before.
const CONTEXT_PEER_BOUND_OUT: &[Field] = &[
    f("mode", Type::Str),
    opt("head", Type::Str),
    opt("criteria", Type::Str),
    // Gained within contract 1, as `status.corpus` was (ADR-6fd69efb629c): the
    // sibling a claimed task designates, null in orientation and on a task
    // designating none (ADR-a8f9c603a0e7).
    opt("method", Type::Str),
    f(
        "constraints",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("constraint", Type::Str),
            opt("home", Type::Str),
            // Gained within contract 1: the accepted ADRs that amend this one
            // in part, empty for a rule nothing amends (ADR-9ee76b578257).
            f("amended_by", Type::Strings),
            // Gained within contract 1: what holds the rule, as `<path>#<symbol>`
            // entries (ADR-25584c56c1a7). Non-empty, the rule is served by its
            // title and `constraint` is the empty string rather than retyped.
            f("enforced_by", Type::Strings),
        ]),
    ),
    f(
        "peer_constraints",
        Type::Array(&[
            f("peer", Type::Str),
            f("commit", Type::Str),
            f(
                "constraints",
                Type::Array(&[
                    f("id", Type::Str),
                    f("short", Type::Str),
                    f("title", Type::Str),
                    f("constraint", Type::Str),
                    f("enforced_by", Type::Strings),
                ]),
            ),
        ]),
    ),
    f(
        "proposed",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            opt("home", Type::Str),
        ]),
    ),
    f(
        "specs",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
        ]),
    ),
    f(
        "tasks",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("status", Type::Str),
            f("ready", Type::Bool),
            f("unblocks", Type::Num),
            f("state", Type::Str),
        ]),
    ),
    f("log", Type::Strings),
    f("ready", Type::Num),
    f("blocked", Type::Num),
    f("finished_elsewhere", Type::Num),
    f("warnings", Type::Strings),
];

/// `context --peers`: the same document, each task carrying the peer it
/// lives in (ADR-67f7abf3657e). A second document and not a field that is
/// always there, as for `claim` below: a caller who did not ask for the peers
/// sees exactly the bytes it saw before.
const CONTEXT_PEERS_OUT: &[Field] = &[
    f("mode", Type::Str),
    opt("head", Type::Str),
    opt("criteria", Type::Str),
    // Gained within contract 1, as `status.corpus` was (ADR-6fd69efb629c): the
    // sibling a claimed task designates, null in orientation and on a task
    // designating none (ADR-a8f9c603a0e7).
    opt("method", Type::Str),
    f(
        "constraints",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("constraint", Type::Str),
            opt("home", Type::Str),
            // Gained within contract 1: the accepted ADRs that amend this one
            // in part, empty for a rule nothing amends (ADR-9ee76b578257).
            f("amended_by", Type::Strings),
            // Gained within contract 1: what holds the rule, as `<path>#<symbol>`
            // entries (ADR-25584c56c1a7). Non-empty, the rule is served by its
            // title and `constraint` is the empty string rather than retyped.
            f("enforced_by", Type::Strings),
        ]),
    ),
    f(
        "proposed",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            opt("home", Type::Str),
        ]),
    ),
    f(
        "specs",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
        ]),
    ),
    f(
        "tasks",
        Type::Array(&[
            f("id", Type::Str),
            f("short", Type::Str),
            f("title", Type::Str),
            f("status", Type::Str),
            f("ready", Type::Bool),
            f("unblocks", Type::Num),
            f("state", Type::Str),
            // The declared peer the task lives in, null for one of this
            // corpus (ADR-67f7abf3657e). A peer's task is listed only when it
            // is ready over there: open, unblocked and held by nobody in that
            // peer's own claims.
            opt("peer", Type::Str),
        ]),
    ),
    f("log", Type::Strings),
    f("ready", Type::Num),
    f("blocked", Type::Num),
    f("finished_elsewhere", Type::Num),
    f("warnings", Type::Strings),
];

// The claim taken, and nothing about corpora the reader did not declare
// (ADR-ed3e14d0f991).
const CLAIM_OUT: &[Field] = &[
    f("task", Type::Str),
    f("holder", Type::Str),
    f("expires", Type::Str),
    f("warnings", Type::Strings),
];

/// The same document on a task naming a method: its text, as `ank skills
/// <name>` prints it (ADR-cfc74e53a744). A document of its own rather than a
/// null on every claim, for the reason [`CLAIM_OUT_ELSEWHERE`] gives.
const CLAIM_OUT_METHOD: &[Field] = &[
    f("task", Type::Str),
    f("holder", Type::Str),
    f("expires", Type::Str),
    f("warnings", Type::Strings),
    f("method_body", Type::Str),
];

/// The same document, plus the live claims this identity already holds in the
/// other corpora the reader declared in `corpora.yml` (ADR-ed3e14d0f991).
///
/// **A second document and not a field that is always there.** A document may
/// gain a field within a contract version, and gaining one here would still be
/// a byte a caller who declared no corpus sees that it did not see before —
/// which is the one thing the decision says such a caller must not pay. `log`
/// already declares two documents for two calls; this declares two for two
/// readers, and a client binds `claims_elsewhere` where it is present exactly
/// as it binds either shape of `log`.
const CLAIM_OUT_ELSEWHERE: &[Field] = &[
    f("task", Type::Str),
    f("holder", Type::Str),
    f("expires", Type::Str),
    f("warnings", Type::Strings),
    f(
        "claims_elsewhere",
        Type::Array(&[
            f("task", Type::Str),
            // Where the reader declared that corpus, never the repository
            // identity: the map is keyed on the tree a reader stands in
            // (ADR-96174f1ac2b7), which is not the corpus the claim is in.
            f("corpus", Type::Str),
            f("expires", Type::Str),
        ]),
    ),
];

/// Both: a task naming a method, claimed by an identity holding a claim in a
/// declared corpus.
const CLAIM_OUT_ELSEWHERE_METHOD: &[Field] = &[
    f("task", Type::Str),
    f("holder", Type::Str),
    f("expires", Type::Str),
    f("warnings", Type::Strings),
    f("method_body", Type::Str),
    f(
        "claims_elsewhere",
        Type::Array(&[
            f("task", Type::Str),
            // Where the reader declared that corpus, never the repository
            // identity: the map is keyed on the tree a reader stands in
            // (ADR-96174f1ac2b7), which is not the corpus the claim is in.
            f("corpus", Type::Str),
            f("expires", Type::Str),
        ]),
    ),
];

const STATUS_OUT: &[Field] = &[
    // The first field gained under the contract, and the demonstration of what
    // CONTRACT_VERSION promises: a document may gain a field within a version and
    // may never lose, rename or retype one, so this arrives at 1 and the version
    // does not move (ADR-621a7fd96ce1, ADR-6fd69efb629c). A client written against
    // `status --json` yesterday keeps working, which is the whole of what the
    // breaking change was spent to buy.
    opt("corpus", Type::Str),
    opt("branch", Type::Str),
    opt("default_branch", Type::Str),
    f(
        "identity",
        Type::Object(&[f("value", Type::Str), f("source", Type::Str)]),
    ),
    opt(
        "claim",
        Type::Object(&[
            f("id", Type::Str),
            f("expires", Type::Str),
            f("lapsed", Type::Bool),
            // When the claim was taken, as its record stores it: gained under
            // the contract, like `corpus` above (TASK-3c1622d65f0d).
            f("claimed", Type::Str),
        ]),
    ),
    opt(
        "drift",
        Type::Object(&[f("branch", Type::Str), f("entities", Type::Num)]),
    ),
    f(
        "also_held",
        Type::Array(&[
            f("id", Type::Str),
            f("expires", Type::Str),
            f("claimed", Type::Str),
        ]),
    ),
    f("remote", Type::Bool),
    // The remote claims travel on when it is not origin: `ank` when the
    // repository has a remote by that name, null otherwise (ADR-b6fe84504ff2).
    opt("coordination_remote", Type::Str),
    // Null when `--remote` was not given, which is not zero: zero would say
    // this checkout's `refs/ank/*` match origin's, and without the flag nothing
    // was compared (TASK-6596aae0713c). `stale` is a ref both planes carry
    // pointing at different objects, `absent` a ref origin holds and this
    // checkout does not.
    opt(
        "refs",
        Type::Object(&[f("stale", Type::Num), f("absent", Type::Num)]),
    ),
    f(
        "elsewhere",
        Type::Array(&[
            f("id", Type::Str),
            opt("title", Type::Str),
            opt("holder", Type::Str),
            opt("expires", Type::Str),
            opt("seen", Type::Str),
            opt("claimed", Type::Str),
        ]),
    ),
    f("constraints", Type::Num),
    f("queue", Type::Num),
    f("unmerged", Type::Num),
    f("faults", Type::Num),
    f("signals", Type::Num),
    // Of `signals`, the ones owing nothing (ADR-61c273118d97).
    f("unowed", Type::Num),
];

/// `status --peers`: the same document, every claim of each declared peer
/// added to `elsewhere` with the peer it lives in, and `constraints` counting
/// the peer ADRs that bind this perimeter too (ADR-67f7abf3657e).
const STATUS_PEERS_OUT: &[Field] = &[
    // The first field gained under the contract, and the demonstration of what
    // CONTRACT_VERSION promises: a document may gain a field within a version and
    // may never lose, rename or retype one, so this arrives at 1 and the version
    // does not move (ADR-621a7fd96ce1, ADR-6fd69efb629c). A client written against
    // `status --json` yesterday keeps working, which is the whole of what the
    // breaking change was spent to buy.
    opt("corpus", Type::Str),
    opt("branch", Type::Str),
    opt("default_branch", Type::Str),
    f(
        "identity",
        Type::Object(&[f("value", Type::Str), f("source", Type::Str)]),
    ),
    opt(
        "claim",
        Type::Object(&[
            f("id", Type::Str),
            f("expires", Type::Str),
            f("lapsed", Type::Bool),
            // When the claim was taken, as its record stores it: gained under
            // the contract, like `corpus` above (TASK-3c1622d65f0d).
            f("claimed", Type::Str),
        ]),
    ),
    opt(
        "drift",
        Type::Object(&[f("branch", Type::Str), f("entities", Type::Num)]),
    ),
    f(
        "also_held",
        Type::Array(&[
            f("id", Type::Str),
            f("expires", Type::Str),
            f("claimed", Type::Str),
        ]),
    ),
    f("remote", Type::Bool),
    // The remote claims travel on when it is not origin: `ank` when the
    // repository has a remote by that name, null otherwise (ADR-b6fe84504ff2).
    opt("coordination_remote", Type::Str),
    // Null when `--remote` was not given, which is not zero: zero would say
    // this checkout's `refs/ank/*` match origin's, and without the flag nothing
    // was compared (TASK-6596aae0713c). `stale` is a ref both planes carry
    // pointing at different objects, `absent` a ref origin holds and this
    // checkout does not.
    opt(
        "refs",
        Type::Object(&[f("stale", Type::Num), f("absent", Type::Num)]),
    ),
    f(
        "elsewhere",
        Type::Array(&[
            f("id", Type::Str),
            opt("title", Type::Str),
            opt("holder", Type::Str),
            opt("expires", Type::Str),
            opt("seen", Type::Str),
            opt("claimed", Type::Str),
            // The declared peer whose refs carry the claim, null for one of
            // this corpus (ADR-67f7abf3657e). A peer's claim is shown and never
            // arbitrated: claims stay per repository (ADR-ed3e14d0f991).
            opt("peer", Type::Str),
        ]),
    ),
    f("constraints", Type::Num),
    f("queue", Type::Num),
    f("unmerged", Type::Num),
    f("faults", Type::Num),
    f("signals", Type::Num),
    // Of `signals`, the ones owing nothing (ADR-61c273118d97).
    f("unowed", Type::Num),
];

const CHECK_OUT: &[Field] = &[
    f("faults", Type::Num),
    f("signals", Type::Num),
    // Of `signals`, the ones owing nothing (ADR-61c273118d97).
    f("unowed", Type::Num),
    f("tasks", Type::Num),
    f("adr", Type::Num),
    f("hot_files", Type::Num),
    f("plane_bytes", Type::Num),
    f("pruned", Type::Strings),
    f(
        "findings",
        Type::Array(&[
            f("level", Type::Str),
            // The rule that fired, one stable word per rule (ADR-df1035934387),
            // and the word `check --kind` takes.
            f("kind", Type::Str),
            f("subject", Type::Str),
            f("message", Type::Str),
            f("note", Type::Strings),
            f(
                "charge",
                Type::Array(&[f("id", Type::Str), f("characters", Type::Num)]),
            ),
            // Whether a reader has something to do about it: always for a
            // fault, and for a signal what its kind declares (ADR-61c273118d97).
            f("owed", Type::Bool),
        ]),
    ),
];

/// What `help --json` returns, which is this description of itself.
const HELP_OUT: &[Field] = &[f(
    "verbs",
    Type::Array(&[
        f("name", Type::Str),
        f("usage", Type::Str),
        f("summary", Type::Str),
        f("group", Type::Str),
        // One of nothing, files, refs or both (ADR-3c8d94a0bbe0).
        f("writes", Type::Str),
        // One of nothing or files: what the verb writes outside the corpus.
        f("outside", Type::Str),
        f("destructive", Type::Bool),
        f("open_world", Type::Bool),
        f(
            "flags",
            Type::Array(&[
                f("name", Type::Str),
                opt("short", Type::Str),
                f("takes_value", Type::Bool),
                f("repeatable", Type::Bool),
            ]),
        ),
        f("notes", Type::Strings),
        f(
            "refuses",
            Type::Array(&[f("code", Type::Num), f("when", Type::Str)]),
        ),
        // Empty on every verb whose subcommands are not kinds of entity.
        f(
            "kinds",
            Type::Array(&[
                f("name", Type::Str),
                f("usage", Type::Str),
                f("summary", Type::Str),
                f("flags", Type::Strings),
                f(
                    "requires",
                    Type::Array(&[
                        f("flag", Type::Str),
                        f("code", Type::Num),
                        f("when", Type::Str),
                    ]),
                ),
                f(
                    "refuses",
                    Type::Array(&[
                        f("flag", Type::Str),
                        f("code", Type::Num),
                        f("when", Type::Str),
                    ]),
                ),
            ]),
        ),
        // Flat, with the path in the name: `tasks` is followed by `tasks.id`,
        // `tasks.title` and the rest. Nesting is how a shape is *written* here,
        // because that is what reads well beside the code; a dotted path is how
        // it is *published*, because this very document would otherwise have to
        // describe its own recursion, and a declaration that recurses into
        // itself does not terminate. No key in any document contains a dot, so
        // the path is unambiguous, and a client that wants the tree splits on
        // one character.
        f(
            "returns",
            Type::Array(&[
                opt("when", Type::Str),
                f(
                    "fields",
                    Type::Array(&[
                        f("name", Type::Str),
                        f("type", Type::Str),
                        f("nullable", Type::Bool),
                        // Null but under an array whose rows are one of
                        // several shapes: there, the alternative this row
                        // belongs to, named as that shape's `when`.
                        opt("when", Type::Str),
                    ]),
                ),
            ]),
        ),
    ]),
)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagSpec {
    pub name: &'static str,
    pub takes_value: bool,
    pub repeatable: bool,
    /// Whether `help` offers it. False for a name the parser knows only so the
    /// verb can refuse it precisely (§9): `help` lists what a caller can use,
    /// and a name that is always rejected is worse than absent there, because
    /// the caller reads an offer.
    pub listed: bool,
}

const fn flag(name: &'static str) -> FlagSpec {
    FlagSpec {
        name,
        takes_value: true,
        repeatable: false,
        listed: true,
    }
}

const fn switch(name: &'static str) -> FlagSpec {
    FlagSpec {
        name,
        takes_value: false,
        repeatable: false,
        listed: true,
    }
}

const fn multi(name: &'static str) -> FlagSpec {
    FlagSpec {
        name,
        takes_value: true,
        repeatable: true,
        listed: true,
    }
}

// A `refused` builder stood here — a `FlagSpec` with `listed: false`, for a name
// the parser accepts only so the verb can refuse it precisely. It had no caller:
// the case it was written for is now carried by `CommandSpec::refuses_globals`,
// which reaches the per-verb page, `--json` and the parser's own error alike. It
// was dead in `cli.rs` before this move and is not carried across, and nothing is
// lost with it — `FlagSpec`'s fields are public, so a surface that needs an
// unlisted flag declares one.

/// One state a verb refuses on, and the code it exits with (§4, §9).
///
/// Carried on the spec rather than only in the verb that raises it, because the
/// question "what will this refuse" is asked *before* the call, and the error is
/// only available after.
#[derive(Debug, Clone, Copy)]
pub struct Refusal {
    /// The code the caller gets back, as a variant and not as a number. The
    /// table is where a client reads what a verb will refuse *before* calling
    /// it, so this field is the contract's most load-bearing integer — which is
    /// exactly why it stopped being one.
    pub code: ExitCode,
    pub when: &'static str,
}

const fn refuses(code: ExitCode, when: &'static str) -> Refusal {
    Refusal { code, when }
}

/// The refusal every path-taking verb performs, declared once and named six
/// times.
///
/// SPEC-49a0cb7a7bea states it for all of them at once — a path naming nothing
/// inside the repository, because it is absolute or because it climbs above the
/// root, is refused with the command to run next and never answered — and the
/// six verbs reach it through one helper, `context::normalised`. One sentence
/// here for one code path there: six literals would be six chances for the same
/// refusal to be described six ways, which is the fourth surface §9 refuses.
const OUTSIDE_THE_REPOSITORY: Refusal = refuses(
    ExitCode::Generic,
    "the path names nothing inside this repository",
);

/// The refusal **every** verb performs, named on the ones that had no other
/// reason to carry a code 1 (§4, §9).
///
/// Measured on 0.8.0 over all twenty-nine verbs: `ank <verb> --zzz-not-a-flag`
/// exited 1 twenty-nine times out of twenty-nine, and thirteen of those verbs
/// listed no code 1 at all — `status` listed no refusal whatever. `refuses` is
/// the array a client filters *before* it calls, so a code the whole surface
/// shares is the one a caller is least able to discover by reading a page and
/// most likely to meet.
const UNPARSEABLE_CALL: Refusal = refuses(
    ExitCode::Generic,
    "a flag this verb does not take, or a value the parser cannot read",
);

/// The store's compare-and-swap, named by every verb that reaches it (§4).
///
/// [`ExitCode::Conflict`] is one of the two codes §4 tells an agentic loop to
/// handle, and until TASK-78431b544d01 it appeared in no verb's refusals: the
/// loop was told to expect a code the table said nobody returned. It is reached
/// wherever a verb reads a version, does something, and writes against the
/// version it read — `claim`, `done`, `release`, `accept`, `read`, `close`,
/// `amend`, `attest` and `edit`, measured by racing concurrent invocations at
/// one entity and counting the exits, and by an editor and a verifier that move
/// the entity from a second process. `log`, `new`, `config` and `archive` were
/// raced the same way and never returned it: they write without swapping.
const ENTITY_MOVED: Refusal = refuses(
    ExitCode::Conflict,
    "the entity moved between the read and the write: redo context, somebody else wrote",
);

/// What `check` and `review` come back with when the corpus has a fault (§4).
///
/// Both verbs said this in a note and neither said it in `refuses`, which is
/// the half a parser reads — so a pipeline filtering the published refusals
/// concluded 8 was nobody's, and the one distinction §4 draws here, a sick
/// corpus against a broken tool, was not in the machine surface at all.
const FINDINGS: Refusal = refuses(
    ExitCode::Findings,
    "the corpus carries at least one fault; a signal alone leaves the code at 0",
);

/// git absent, or too old to answer (§4).
///
/// Measured by emptying `PATH` and calling every verb with arguments good enough
/// to reach the work: thirteen exited 9, and seven of them — `claim`, `log`,
/// `done`, `release`, `close`, `amend` and `init` — published nothing about an
/// environment to repair. The distinction is the one [`ExitCode::Environment`]
/// exists for: none of these is a failure of the agent's work, and a caller
/// reading 9 as 1 goes looking for sound code to fix.
const NO_GIT: Refusal = refuses(
    ExitCode::Environment,
    "git is absent or older than 2.34: an environment to repair, not work that failed",
);

/// One kind a verb writes, and how its flags differ from its siblings' (§9).
///
/// Issue #504: `--constraint` sat in `ank help new` like any optional flag, and
/// the rule that an ADR cannot be written without it was learnt from the exit 7.
/// The requirement and the refusals are declared here so the per-verb page, the
/// per-kind page and `--json` read one list; `tests/help_new.rs` replays every
/// row against `ank new` through the binary, which is what keeps this list and
/// the verb's refusals one fact rather than two.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    /// What an entity of this kind is, in one line, under `ank help new <kind>`.
    pub summary: &'static str,
    /// The flags of the verb this kind takes, in the verb's order. A flag of the
    /// verb absent here and from `refuses` is none of this kind's business.
    pub flags: &'static [&'static str],
    /// A flag whose absence is refused, and why.
    pub requires: &'static [FlagRule],
    /// A flag another kind owns, refused rather than dropped, and why.
    pub refuses: &'static [FlagRule],
}

/// A flag, the code a caller gets back over it, and the reason the verb gives:
/// the text after the colon of its message, so the help and the error say one
/// sentence.
#[derive(Debug, Clone, Copy)]
pub struct FlagRule {
    pub flag: &'static str,
    pub code: ExitCode,
    pub when: &'static str,
}

const fn required(flag: &'static str, when: &'static str) -> FlagRule {
    FlagRule {
        flag,
        code: ExitCode::Prerequisite,
        when,
    }
}

const fn foreign(flag: &'static str, when: &'static str) -> FlagRule {
    FlagRule {
        flag,
        code: ExitCode::Generic,
        when,
    }
}

const TITLE_REQUIRED: FlagRule = required("--title", "a one-line title");
const SCOPE_REQUIRED: FlagRule = required(
    "--scope",
    "it is the only thing attaching an entity to code",
);
const NOT_WORK: &str = "a spec is a document, not work";

/// The three kinds `ank new` writes. An adr-only flag is one more name in the
/// adr's `flags` and one more `foreign` row on the other two.
const NEW_KINDS: &[Kind] = &[
    Kind {
        name: "task",
        summary: "work to claim, with a criterion that is frozen at claim and closed with proof",
        flags: &[
            "--title",
            "--scope",
            "--criteria",
            "--blocked-by",
            "--verify",
            "--no-verify",
            "--method",
            "--body",
        ],
        requires: &[TITLE_REQUIRED, SCOPE_REQUIRED],
        refuses: &[
            foreign("--supersedes", "a task supersedes nothing"),
            foreign("--reference", "what a task depends on is blocked_by"),
            foreign("--constraint", "a task is work, and an ADR binds"),
            foreign(
                "--amends",
                "a task amends nothing, it is work under a decision",
            ),
            foreign(
                "--enforced-by",
                "a task is work, and only a rule is enforced",
            ),
        ],
    },
    Kind {
        name: "adr",
        summary: "a decision, born proposed and binding nobody until accept ratifies it",
        flags: &[
            "--title",
            "--scope",
            "--constraint",
            "--supersedes",
            "--amends",
            "--enforced-by",
            "--body",
        ],
        requires: &[
            TITLE_REQUIRED,
            SCOPE_REQUIRED,
            required("--constraint", "the binding rule, in one sentence"),
        ],
        refuses: &[
            foreign("--verify", "an ADR declares no verifier"),
            foreign("--no-verify", "an ADR declares no verifier"),
            foreign("--method", "an ADR is a decision, not work"),
            foreign("--reference", "an ADR binds rather than cites"),
            foreign("--criteria", "an ADR is a decision, not work"),
            foreign("--blocked-by", "an ADR is a decision, not work"),
        ],
    },
    Kind {
        name: "spec",
        summary: "a document of the specification, born proposed and ratified on its own",
        flags: &[
            "--title",
            "--scope",
            "--supersedes",
            "--reference",
            "--body",
        ],
        requires: &[TITLE_REQUIRED, SCOPE_REQUIRED],
        refuses: &[
            foreign("--constraint", "a spec describes, and an ADR binds"),
            foreign("--criteria", NOT_WORK),
            foreign("--blocked-by", NOT_WORK),
            foreign("--verify", NOT_WORK),
            foreign("--no-verify", NOT_WORK),
            foreign("--method", NOT_WORK),
            foreign(
                "--amends",
                "a spec describes, and only a decision amends a decision",
            ),
            foreign(
                "--enforced-by",
                "a spec describes, and only a rule is enforced",
            ),
        ],
    },
];

/// Global flags, deliberately limited to three (§4). `--json` is available on
/// every command without exception: full scriptability is an invariant, not an
/// option — hence adding them mechanically to each command's surface rather
/// than declaring them per command, which would leave room to forget one.
pub const GLOBAL_FLAGS: &[FlagSpec] = &[
    switch("--json"),
    switch("--quiet"),
    flag("--repo"),
    // The second half of an address (ADR-9e56318631f3). `--repo` says which
    // corpus; this says which tree that corpus is anchored to. Long form only:
    // §4 gives `-w` to nothing, and a short form is an addition to that table
    // rather than a consequence of declaring a flag here.
    flag("--worktree"),
];

/// The short forms of §4 (ADR-1f70ce2c3eac), and the whole of them.
///
/// One table rather than a letter beside each declaration: `--scope` and
/// `--criteria` are declared in three [`CommandSpec`]s each, and three
/// declarations of one letter are three chances for two of them to disagree.
/// Here a letter can only mean one thing, which is exactly the property §4
/// claims for it.
///
/// The letter is the first letter of the long flag, without exception. Where
/// several long flags share one, exactly one takes it and the others keep only
/// their long form — a `-s` that meant `--status` under `find` and `--scope`
/// under `new` would not be a saving but a silent wrong answer.
pub const SHORT_FORMS: &[(&str, char)] = &[
    ("--json", 'j'),
    ("--quiet", 'q'),
    ("--repo", 'r'),
    ("--blocked-by", 'b'),
    ("--criteria", 'c'),
    ("--limit", 'l'),
    ("--proof", 'p'),
    ("--status", 's'),
    ("--type", 't'),
    ("--unset", 'u'),
    ("--verify", 'v'),
];

/// The short form of a long flag, if §4 gave it one.
pub fn short_of(long: &str) -> Option<char> {
    SHORT_FORMS
        .iter()
        .find(|(name, _)| *name == long)
        .map(|(_, c)| *c)
}

/// The long flag a letter stands for, anywhere. Whether that flag is legal on
/// the verb being parsed is a separate question, and asking it separately is
/// what lets the error say "not for this verb" instead of "no such flag".
pub fn long_of(c: char) -> Option<&'static str> {
    SHORT_FORMS
        .iter()
        .find(|(_, letter)| *letter == c)
        .map(|(name, _)| *name)
}

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    /// **When** the verb is reached for, which is the heading `ank help` prints
    /// it under (ADR-cfc74e53a744). One of [`GROUPS`], and never a claim about
    /// who may run it: `check` sits under keeping the corpus honest whether a
    /// human or an agent types it, and the refusal machinery consults no caller.
    ///
    /// Declared here for the reason `coordinates` and `renews` are: a field is
    /// how the compiler asks the question of every verb that is ever added. A
    /// list beside the renderer would let a twenty-second verb arrive with no
    /// home and drop off the end of the listing, which is the failure the
    /// grouping exists to make impossible rather than to create.
    pub group: &'static str,
    /// What the verb does, in one line, printed by both surfaces of §9: the
    /// listing shows it beside the verb, and `ank help <verb>` above the flags.
    pub summary: &'static str,
    /// Mandatory subcommands, as in `new task` / `new adr`.
    pub subcommands: &'static [&'static str],
    /// What each subcommand takes, requires and refuses, where the subcommand
    /// is a kind of entity and those differ by kind. Empty for every verb but
    /// `new`, and `ank help <verb> <kind>` answers only where it is not.
    pub kinds: &'static [Kind],
    /// How many positionals, after the subcommand, the verb refuses to run
    /// without (GitHub #780). Not read off `positional_help`, because that line
    /// is written for a reader and is not exact about it: `find` prints
    /// `<query>` and lists everything without one, `log` prints `[<id>]
    /// [<message>]` and refuses with neither. Measured against the binary by
    /// `crates/ank-cli/tests/mcp.rs`, which calls every verb that takes a
    /// positional without one and holds the answer to this number.
    pub min_positionals: usize,
    pub max_positionals: usize,
    pub positional_help: &'static str,
    pub flags: &'static [FlagSpec],
    /// The states this verb refuses on, with their codes (§9).
    pub refuses: &'static [Refusal],
    /// Global flags this verb refuses by name (§4). Empty for every verb but
    /// two. `init` refuses `--repo`: the flag names a repository that already
    /// carries a `.ank/`, and `init` is what produces one. `watch` refuses
    /// `--repo` and `--worktree`: both address *a* corpus, and the watcher is
    /// told which corpora to keep warm by the reader's declaration and by
    /// nothing else (ADR-4b45f344344f) -- a flag that looked like it named one
    /// would be the discovery that decision refuses, offered from the caller's
    /// side.
    ///
    /// Declared here rather than only in the verb, because §9 forbids offering
    /// a name the verb rejects by design — so the same list has to reach the
    /// per-verb page, `--json`, and the parser's own error, and a global hidden
    /// from one rendering and not the others would be that defect in a quieter
    /// place.
    pub refuses_globals: &'static [&'static str],
    /// What the usage line cannot carry and the caller needs before calling: a
    /// value's grammar, or what interprets it. One line each.
    pub notes: &'static [&'static str],
    /// Whether the verb **coordinates**, and so requires git 2.34 or newer
    /// inside a repository (ADR-9307e5d214a7).
    ///
    /// The distinction is not between git and something else, it is between
    /// coordinating — which needs an arbiter — and reading a corpus, which
    /// needs a parser. A verb that only reads or writes entities answers on the
    /// files alone, and `check` runs the half of its invariants that needs no
    /// arbiter rather than refusing.
    ///
    /// Declared here rather than as a list beside the dispatch, for the reason
    /// that matters more than tidiness: the field makes the compiler ask the
    /// question of every verb that is ever added. A separate enumeration would
    /// let a new coordinating verb default to silence, which is the shape of
    /// the defect this ADR corrects — a property of the verb decided somewhere
    /// the verb is not.
    pub coordinates: bool,
    /// Whether running this verb is **work on the task the caller holds**, and
    /// so renews its lease (§3, ADR-0bb7ea8991bc).
    ///
    /// Declared here for the reason `coordinates` is, and the reason is the
    /// stronger of the two: §3 states a rule — the holder's verbs against the
    /// held task — precisely because a list of verb names is what goes stale
    /// when a verb is added. A field is how a rule is asked of every verb; a
    /// list beside the dispatch would let a new one default to renewing nothing,
    /// which is the failure this ADR corrects wearing a different hat.
    pub renews: Renews,
    /// Whether the verb leaves bytes in the corpus: files under `.ank/`, refs
    /// under `refs/ank/`, both or neither (ADR-3c8d94a0bbe0).
    ///
    /// Declared here for the reason `coordinates` and `renews` are, and it is
    /// the decision this field replaces that proved the reason: two lists of
    /// verbs inside a constraint, which went stale once per new route, silently.
    /// A field is asked of every verb by the compiler, `help --json` carries it,
    /// and the workspace suite runs every verb declaring [`Writes::Nothing`] on
    /// a scratch corpus and fails on what it leaves behind.
    pub writes: Writes,
    /// What the verb writes outside the corpus, which [`Writes`] does not
    /// answer for (GitHub #781): the harness's settings, the reader's
    /// declarations, the binary. See [`crate::writes::Outside`].
    pub outside: crate::writes::Outside,
    /// Whether the verb **destroys or retires** what the corpus held, rather
    /// than adding to it or changing what a later verb changes back: `accept`
    /// makes a proposal binding and is undone by nothing but a supersession,
    /// `close` ends a task no verb reopens, `archive` moves entities out of the
    /// live corpus, and `migrate` rewrites the layout in place. A claim is
    /// released, a field edited again, a criterion amended, a hook removed;
    /// none of those is this.
    ///
    /// Declared rather than inferred from [`Writes`], because a claim and a
    /// close both write `both` and only one of them is the act a client should
    /// be asked twice about. `ank mcp` derives `destructiveHint` from it.
    pub destructive: bool,
    /// Whether the verb **reaches beyond the repository and its own
    /// remotes**: a release service, a package registry, anything a reader did
    /// not name as part of this corpus. A push to `origin` is not this; it is
    /// the repository's own remote, which `claim` and `accept` already use.
    /// `ank mcp` derives `openWorldHint` from it.
    pub open_world: bool,
    /// The document the verb returns under `--json`, declared once and rendered
    /// by `help --json` (ADR-6fd69efb629c).
    ///
    /// Declared here for the reason `coordinates` and `renews` are, and the
    /// reason is sharper for this one: a verb added without a shape is a verb
    /// whose output nothing describes, and the compiler is the only thing that
    /// asks every verb the question. A list of shapes kept beside the renderer
    /// would let the twenty-third verb answer with a document no client can
    /// bind, silently.
    ///
    /// The `contract` field is on every document and is on no list here; the
    /// rendering adds it, because it is universal by construction.
    pub output: &'static [Shape],
    /// The task that carries the implementation, **while it does not exist**.
    /// It is therefore also the marker of an unrouted verb: a command that
    /// [`dispatch`] reaches clears the field, so the two never drift apart the
    /// way the module headers did.
    pub owner_task: Option<&'static str>,
}

/// The moments a verb is reached for, in the order `ank help` prints them
/// (ADR-cfc74e53a744).
///
/// A group says **when** a verb is used and never **who** may use it. The
/// layering ADR-cfc74e53a744 removed was the residue of an agent surface and a
/// human surface — headings that told a caller which verbs were theirs, behind
/// a wall built from `$ANK_AGENT`, which the caller sets itself. Nothing here
/// reopens that: the distinction is the one between a map and a gate.
///
/// Lowercase, because a heading here is a signpost and not a title. The order
/// is the reader's path through the tool, so `run the loop` comes first for the
/// same reason §4 does.
pub const GROUPS: &[&str] = &[
    "run the loop",
    "shape the work",
    "look around",
    "keep the corpus honest",
    "set up a repository",
];

/// The keys `ank config` addresses, and the note that names them, from one
/// table (TASK-b08d090f699c).
///
/// **One declaration, two renderings.** The set was a literal in `ank-cli` and
/// a space-separated sentence in `config`'s own note, held together by a test
/// that compared them; a third consumer arrived when the terminal reader had to
/// list every key -- and the reader may not link `ank-cli` (ADR-8bd76e8d7c4e),
/// so it could reach neither the list nor anything but the note's own bytes to
/// split. What a caller needs is the set, so the set is what is declared, and
/// the note is `concat!`-ed from it at compile time rather than written beside
/// it. `ank-cli`'s `KEYS` is this constant, the note below is this constant,
/// and a key added here reaches all three surfaces with no second edit.
///
/// A macro because a note is a `&'static str` inside a `const` table: joining a
/// slice at run time would need an allocation the table cannot hold, and
/// `concat!` takes literals rather than constants. So the literals are written
/// once, in the macro's own invocation, and expanded into both shapes.
macro_rules! config_keys {
    ($($key:literal),+ $(,)?) => {
        /// The keys `ank config` addresses, spelled the way §4's table spells
        /// them, and the whole of them.
        pub const CONFIG_KEYS: &[&str] = &[$($key),+];

        /// [`CONFIG_KEYS`] as `config`'s own note renders them: the word
        /// `keys:` and the set, space-separated.
        pub const CONFIG_KEYS_NOTE: &str = concat!("keys:" $(, " ", $key)+);
    };
}

config_keys!(
    "schema",
    "requires_ank",
    "context_budget",
    "claim_ttl_max",
    "claim_ttl_default",
    "default_branch",
    "peers.<name>",
    "verifiers.<name>.run",
    "verifiers.<name>.timeout",
    "verifiers.<name>.default",
    "verifiers.<name>.inputs",
    "verifiers.<name>.vars.<NAME>",
    "verifiers.<name>.inherit_env",
    "verifiers.<name>.cwd",
    "proof.reuse_max_age",
    "verifier_jobs",
    "verifier_lock",
    "permissions.enforce",
    "weight.hot_files",
    "weight.plane_bytes",
    "guard.corpus",
    "guard.edit",
    "check.severity.<kind>",
    "ratify.require_signature",
);

// ---------------------------------------------------------------------------
// What a refused push does to the exit code (ADR-af533e7a3e03)
// ---------------------------------------------------------------------------
//
// The constraint: a verb whose whole product is a ref exits non-zero when the
// push of that ref is refused, a verb that also wrote to disk degrades and
// exits zero, and **which of the two a verb is, its help says** — a caller
// never has to infer it from what the verb happens to touch.
//
// Three sentences, one per class, named from the table rather than written out
// at each verb. Eight coordinating verbs spelling one rule eight ways would be
// that same inference wearing a uniform: two of the eight would drift, and the
// caller reading the drifted one would be told something the binary does not
// do. A verb picks a side here; it does not get to describe one.
//
// Measured on ank 0.7.0 against a corpus whose origin is a path that does not
// exist: `claim`, `log` and `done` warn and exit 0; `release` and `close` exit
// 0 with the local write standing; `attest --detached` exits 9; `accept` writes
// no ref under `refs/ank/` at all, and neither does `init`. `accept` has written
// one since ADR-5e47007a75be, and it is on the failing side: the ref is the
// ratification, and the file follows it only once the remote holds it.

/// One ratification, as `accept` reports it: the whole document for one id,
/// and a row of `accepted` for several. `tag` is the tag object
/// `refs/ank/ratify/<id>` holds, and `anchor` the hash its message carries
/// (ADR-5e47007a75be).
const ACCEPTED: &[Field] = &[
    f("id", Type::Str),
    f("kind", Type::Str),
    f("status", Type::Str),
    opt("superseded", Type::Str),
    f("tag", Type::Str),
    f("anchor", Type::Str),
    // The commit `--reanchor` moved the anchor from, and null otherwise.
    opt("reanchored", Type::Str),
];

/// The verb wrote to disk as well, so the ref is not the whole product and the
/// exit code does not depend on the push (§2). A remote that refuses the write
/// for a reason of its own is named with that reason (ADR-aaee5307b34c); the
/// one verb for which a refusal is not a degradation, `claim`, says so in its
/// refusals.
pub const PUSH_DEGRADES: &str =
    "the ref is not the whole product: a push that does not reach the remote leaves the write \
     standing in this clone, and the verb exits 0; a remote that refuses the write is named \
     with its reason";

/// The ref is the whole product on at least one path, so a refused push is a
/// failure. Which path is the verb's own business to name, and the verb that
/// carries this today names it in a refusal.
pub const PUSH_FAILS: &str =
    "where the ref is the whole product a push the remote refuses is a failure and not a \
     warning, and the verb exits non-zero rather than degrading";

/// The verb coordinates but pushes nothing, so no remote can move its exit
/// code. Stated rather than left out: silence is exactly the inference
/// ADR-af533e7a3e03 forbids, and a verb that needs git is the one a caller
/// would guess wrong about.
pub const PUSH_NONE: &str = "this verb pushes no ref, so no remote can change its exit code";

/// The three, for a caller — or a test — checking that a verb states one.
pub const PUSH_NOTES: &[&str] = &[PUSH_DEGRADES, PUSH_FAILS, PUSH_NONE];

/// The twelve verbs of §4, plus `init` and `help` (§9).
///
/// **The order is the specification's, and it is load-bearing**: §4 puts the
/// loop first — `context claim show log done`, then `release new find` — and
/// the rest after it. `help` groups this table by [`GROUPS`] and keeps this
/// order inside each group (ADR-cfc74e53a744): the grouping is a second axis
/// laid over §4's order, not a re-sort, so a verb never moves relative to its
/// neighbours and sorting this list would still erase what §4 says.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "context",
        group: "run the loop",
        renews: Renews::Held,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "what binds this perimeter and what is claimable; with a claim held, the criterion and the constraints in full",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<path>]",
        flags: &[flag("--limit"), switch("--since"), switch("--peers")],
        refuses: &[
            OUTSIDE_THE_REPOSITORY,
            refuses(ExitCode::Generic, "--limit is not a number"),
            refuses(ExitCode::Transition, "--since with no claim held by this agent: the cursor is the lease"),
        ],
        notes: &[
            "a constraint is never truncated in execution mode; a cut is always announced",
            "--since names the entities whose file changed, and the claims and completions recorded, at or after the held claim's expires minus its ttl, by id and never by content; it renews that claim, so the cursor moves when it is read",
            "--peers adds, in orientation, the tasks ready in each declared peer, addressed <id>@<peer> and never offered as the next claim; the path narrows this corpus only",
            "under a claim, the constraints a declared peer binds onto the task's scope are served in full in a section of their own naming the peer and the default-branch commit read, and never enter the frozen hash",
        ],
        refuses_globals: &[],
        output: &[
            when("without --since", CONTEXT_OUT),
            when("with --since", CONTEXT_SINCE_OUT),
            when("with --peers", CONTEXT_PEERS_OUT),
            when("under a claim a declared peer binds", CONTEXT_PEER_BOUND_OUT),
        ],
        owner_task: None,
    },
    CommandSpec {
        name: "claim",
        group: "run the loop",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        summary: "takes the task and freezes its done_criteria by hash; refuses one held, blocked, or finished on another branch",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[flag("--criteria"), flag("--ttl")],
        refuses: &[
            refuses(ExitCode::Unavailable, "the task is held by another agent, or finished on another branch"),
            refuses(ExitCode::Prerequisite, "the task is blocked, or has no done_criteria to freeze"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            NO_GIT,
            // ADR-aaee5307b34c: a refusal names no holder, and 4 would send a
            // loop to the next task, which the same remote refuses in turn.
            refuses(
                ExitCode::Environment,
                "the remote refused the claim for a reason of its own, named verbatim: nothing is claimed",
            ),
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            refuses(
                ExitCode::Transition,
                "the task is closed or already done: there is no transition to in_progress from either",
            ),
        ],
        notes: &[
            "--criteria sets a criterion the task does not have, and records it as the claimer's; it never replaces one",
            // §2's own example: the claim holds in this clone, the work goes on,
            // and the risk of a concurrent claim is displayed rather than hidden.
            PUSH_DEGRADES,
        ],
        refuses_globals: &[],
        output: &[
            one(CLAIM_OUT),
            when("this identity holds a live claim in another corpus the reader declared", CLAIM_OUT_ELSEWHERE),
            when("the task names a method", CLAIM_OUT_METHOD),
            when("the task names a method, and this identity holds a live claim in another corpus the reader declared", CLAIM_OUT_ELSEWHERE_METHOD),
        ],
        owner_task: None,
    },
    CommandSpec {
        name: "show",
        group: "run the loop",
        renews: Renews::Named,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "the entity whole, frontmatter and body, byte for byte",
        subcommands: &[],
        kinds: &[],
        // As many ids as the caller names, read in one process: a client that
        // reads forty entities starts one ank and not forty, and the git
        // processes it starts do not grow with the ids (ADR-cc65f1388a71,
        // issue #893).
        min_positionals: 1,
        max_positionals: usize::MAX,
        positional_help: "<id>...",
        flags: &[],
        refuses: &[
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            UNPARSEABLE_CALL,
        ],
        notes: &[
            "several ids print each entity as show prints it alone, in the order given, and an id given twice once, at its first position; --json is then one document whose entities are the one-id documents without contract",
            "one id that names nothing, or a prefix matching several, refuses the whole call: nothing is printed, and every id that failed is named",
        ],
        refuses_globals: &[],
        // The one-id documents are what they were before several ids were
        // read, so no client of them breaks (ADR-6fd69efb629c).
        output: &[
            when("over a task", SHOW_TASK),
            when("over an ADR", SHOW_ADR),
            when("over a spec", SHOW_SPEC),
            when("over a log entry", SHOW_OTHER),
            when("with two or more ids", SHOW_MANY),
        ],
        owner_task: None,
    },
    CommandSpec {
        name: "log",
        group: "run the loop",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        // **The claim is a condition on the subject, not on the write** (§4,
        // ADR-25f977377fa0). A claim arbitrates work, and only an `open` or
        // `in_progress` task has work left to arbitrate: an ADR, a spec, and a
        // task already `done` or `closed` each take an entry with no claim held
        // and none taken.
        //
        // This line and the refusal below both said the write needs the claim,
        // flatly. That was the whole rule when it was written and became
        // narrower than the rule the day a correction gained somewhere to land
        // on a settled task (TASK-c34392707a7b). A help line narrower than the
        // binary is read as the binary refusing, which is the failure §9 exists
        // to prevent.
        summary: "an id alone reads the log; an id and a message appends one and renews the claim, needed where a claim arbitrates work and not on a done or closed task",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 2,
        // Both optional, and what is given decides which of the two things the
        // verb does: an id alone reads, a message writes (§4).
        positional_help: "[<id>] [<message>]",
        flags: &[flag("--method")],
        refuses: &[
            refuses(ExitCode::Transition, "writing to an open or in_progress task with no claim held by this agent"),
            refuses(ExitCode::Prerequisite, "--method names no sibling skill this binary carries"),
            refuses(ExitCode::Generic, "--method given with an id or a message"),
            NO_GIT,
        ],
        notes: &[
            "a done or closed task has to be named: HEAD never points at one",
            // Describes the flag and never tells anybody to use it: the
            // instruction to write the entry lives in a sibling's body alone
            // (ADR-a8f9c603a0e7).
            "--method <name> writes an entry about the claimed task whose records is method and whose title is the name, and takes no message",
            // The entry is a file; the ref this verb touches is the renewal of
            // the claim, which is the lease and not the entry.
            PUSH_DEGRADES,
        ],
        refuses_globals: &[],
        output: &[when("reading, `ank log <id>`", &[f("about", Type::Str), f("total", Type::Num), f("shown", Type::Num), f("entries", Type::Array(LOG_ENTRY)), f("machinery", Type::Array(LOG_ENTRY))]), when("appending, `ank log <id> <message>`", &[f("about", Type::Str), f("entry", Type::Str), f("logged", Type::Bool), f("warnings", Type::Strings)])],
        owner_task: None,
    },
    // Before `done`, which it feeds: the run `verify` records is the one the
    // `done` after it reuses (ADR-c621cb9c6739). It writes no file and no ref
    // of the corpus; the registry it fills lives under the git common
    // directory, where `done` already writes it.
    CommandSpec {
        name: "verify",
        group: "run the loop",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        summary: "runs the verifiers config.yml declares that a change touches, and records each run for the done that follows; needs no claim",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[],
        refuses: &[
            refuses(ExitCode::Proof, "a selected verifier ran and said no, or ran out of its timeout"),
            UNPARSEABLE_CALL,
            NO_GIT,
        ],
        notes: &[
            "a file is changed when it was committed on the branch since the merge-base with the default branch, when it is tracked and modified or deleted, or when it is untracked and not ignored",
            "a verifier is selected when one of its inputs globs matches a changed file; one declaring no inputs is always selected",
            "each run is recorded under <git-common-dir>/ank/runs/ with the content key done computes, so a following done reuses a passing one and says reused: local",
            "it writes no proof, no ref and no entity, and the selection is printed and never recorded",
            PUSH_NONE,
        ],
        refuses_globals: &[],
        output: &[one(&[opt("base", Type::Str), f("changed", Type::Num), f("ran", Type::Array(&[f("name", Type::Str), f("verifier", Type::Str), f("ok", Type::Bool)])), f("skipped", Type::Strings)])],
        owner_task: None,
    },
    CommandSpec {
        name: "done",
        group: "run the loop",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        // "the declared verifiers" left out who declares them, and a reader
        // filled the blank with config.yml -- which defines verifiers but never
        // selects any. One agent wrote that reading into the project guide and
        // found out only by running the verb. The task's `verify:` list is what
        // decides, so the page names it (TASK-ca784c5feda4).
        summary: "runs the verifiers the task's verify: list names, records what ran, and moves the task to done; needs the claim, and a proof when that list is empty",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<id>]",
        flags: &[flag("--proof"), switch("--fresh")],
        refuses: &[
            refuses(ExitCode::Proof, "no proof, and the task's verify: list names no verifier to produce one"),
            refuses(ExitCode::Transition, "no claim held by this agent, or the frozen done_criteria has diverged"),
            refuses(ExitCode::Prerequisite, "HEAD names no commit: done needs one to record the close on, and refuses before any verifier runs"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            NO_GIT,
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
        ],
        notes: &[
            "--proof is <type>:<ref>; type is commit, human-review, assertion or test",
            "config.yml defines the verifiers; the task's verify: list decides which of them run",
            "a verifier whose passing run is recorded under <git-common-dir>/ank/runs/ with the same definition and inputs content, no older than proof.reuse_max_age, is reused rather than run, and its entry says reused: local and by whom",
            "--fresh reuses nothing and runs every verifier",
            "a failing verifier's last 20 lines are printed and its whole output kept at <git-common-dir>/ank/output/<task>/<verifier>.out, replaced by the next failure and removed by a pass",
            "the files the branch changed since the default branch outside the task's scope, .ank/ aside, are named in one line and never refused; uncommitted ones only when the task declares verifiers",
            // The task file carries the proof and the new status; the ref is the
            // claim being given up.
            PUSH_DEGRADES,
        ],
        refuses_globals: &[],
        output: &[
            one(&[f("task", Type::Str), f("status", Type::Str), f("commit", Type::Str), opt("branch", Type::Str), f("proofs", Type::Num), f("outside_scope", Type::Strings)]),
            when("a verifier failed, exit 5", &[f("task", Type::Str), f("failed", Type::Str), opt("output", Type::Str)]),
        ],
        owner_task: None,
    },
    CommandSpec {
        name: "release",
        group: "run the loop",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        summary: "hands the task back, with the reason recorded in its log",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<id>]",
        flags: &[flag("--reason")],
        refuses: &[
            refuses(ExitCode::Transition, "no claim held by this agent"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            NO_GIT,
            refuses(
                ExitCode::Prerequisite,
                "no --reason: a claim given up without one tells the next holder nothing",
            ),
        ],
        // The task is back to `open` in the file whatever the remote did; the
        // ref is the claim being deleted. A deletion that did not travel leaves
        // another clone reading a claim this one has given up, which is a risk
        // to state and not a reason to fail: the hand-back stands here.
        notes: &[PUSH_DEGRADES],
        refuses_globals: &[],
        output: &[one(&[f("task", Type::Str), f("status", Type::Str), f("reason", Type::Str), f("warnings", Type::Strings)])],
        owner_task: None,
    },
    CommandSpec {
        name: "new",
        group: "shape the work",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "writes a task, an ADR or a spec that needs no hand finishing",
        subcommands: &["task", "adr", "spec"],
        kinds: NEW_KINDS,
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[
            flag("--title"),
            multi("--scope"),
            flag("--criteria"),
            multi("--blocked-by"),
            flag("--constraint"),
            flag("--supersedes"),
            multi("--reference"),
            multi("--amends"),
            multi("--enforced-by"),
            multi("--verify"),
            switch("--no-verify"),
            flag("--method"),
            flag("--body"),
        ],
        refuses: &[
            refuses(ExitCode::Environment, "no --title or --scope and $EDITOR is unset, so there is nothing to open"),
            refuses(ExitCode::Prerequisite, "--method names no sibling skill this binary carries"),
            UNPARSEABLE_CALL,
        ],
        notes: &[
            "a scope is mandatory: an entity attached to nothing is invisible",
            "--body - reads the body from stdin, so a long one needs no shell quoting",
            "--reference declares what a spec rests on; it takes a spec or an adr, and check resolves it",
            "--amends declares the ADRs an adr changes in part; each stays accepted and binding, and check resolves it",
            "--enforced-by <path>#<symbol> names what holds an adr mechanically; context then serves it by its title, and check confronts the entry with the tree",
            "a new task carries the verifiers config.yml marks default: true; --verify names its own instead, and --no-verify declines them",
            "--method names the sibling skill the work calls for, by its short name (tdd, diagnose); claim prints its text after the criterion, context names the command that prints it, and done never reads it",
            "where finished tasks declared other entries beside a task's --scope, new names them, two of them at least, five at most and the most frequent first, so the scope can widen before --criteria freezes at claim; it adds none itself",
        ],
        refuses_globals: &[],
        output: &[one(NEW_OUT)],
        owner_task: None,
    },
    CommandSpec {
        name: "find",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "searches titles, scopes and criteria; --type spec reaches the specification, --status open lists what remains",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "<query>",
        flags: &[
            multi("--type"),
            flag("--status"),
            flag("--scope"),
            switch("--free"),
            switch("--all"),
            switch("--peers"),
            flag("--fields"),
        ],
        refuses: &[
            refuses(ExitCode::Generic, "--type names a kind the registry does not declare"),
            refuses(ExitCode::Generic, "--scope names nothing inside this repository"),
            refuses(ExitCode::Generic, "--fields without --json, or naming a field outside its vocabulary"),
        ],
        notes: &[
            "--status filters on the stored status; a claimed row still displays as [claimed:who]",
            "a listing counts the open rows a claim would refuse, and names --free",
            "--free keeps the open tasks no live claim's scope overlaps, and says how many it hid",
            "--all includes the entities in .ank/archive/entities/, each row marked archived; without it the archive is neither read nor listed",
            "--peers adds each declared peer's rows after this corpus's, read at the peer's default branch with its claims, addressed <id>@<peer>; --scope narrows this corpus only, and a peer that cannot be read is one warning",
            "--json gives each row a revision, a hex digest of the entity's file and of the files of the log entries about it in identifier order: it moves when one of them does and only then; state, the coordination plane, and what derives from other entities, such as unblocks, are outside it, and without --all so are archived entries",
            // The vocabulary is the registry's frontmatter keys in its order,
            // then the three fields `show --json` derives. This crate depends on
            // nothing, so the list is written here and held to the registry by
            // `find_fields_refuses_without_json_and_names_the_vocabulary_help_lists`
            // (TASK-bc7772260435).
            "--fields <name>,... with --json adds each named field to every row after its own keys, a frontmatter key with the value the entity's file holds and coordination, log_total and log_last (the newest entry of show's log) as show --json gives them; a row whose kind has no such key omits it, a name the row already carries adds nothing, and the order is the vocabulary's: id, type, slug, title, created, author, status, scope, blocked_by, done_criteria, criteria_by, verify, method, proof, verified, schema, version, constraint, see, enforced_by, amends, supersedes, ratified, anchor, references, about, seq, records, coordination, log_total, log_last",
        ],
        refuses_globals: &[],
        // `corpus` and `results[].created` are the second demonstration of what
        // CONTRACT_VERSION promises, after `status.corpus`: a document gains two
        // fields, loses none, renames none, retypes none, and arrives at
        // contract 1 (ADR-6fd69efb629c). `corpus` is optional and for the same
        // reason it is optional on `status` -- a tree with no history is the one
        // corpus that cannot be named, and `null` says so; `created` is not,
        // because every entity the index holds has one. `revision` is the third,
        // on every row (TASK-8b46b41ff47b).
        output: &[
            when("without --peers", &[opt("corpus", Type::Str), f("total", Type::Num), f("shown", Type::Num), f("hidden", Type::Num), f("results", Type::Array(&[f("id", Type::Str), f("kind", Type::Str), f("status", Type::Str), f("state", Type::Str), f("title", Type::Str), f("created", Type::Str), f("archived", Type::Bool), opt("anchored_by", Type::Str), f("revision", Type::Str)]))]),
            // Each row carries the declared peer it lives in, null for one of
            // this corpus (ADR-67f7abf3657e).
            when("with --peers", &[opt("corpus", Type::Str), f("total", Type::Num), f("shown", Type::Num), f("hidden", Type::Num), f("results", Type::Array(&[f("id", Type::Str), opt("peer", Type::Str), f("kind", Type::Str), f("status", Type::Str), f("state", Type::Str), f("title", Type::Str), f("created", Type::Str), f("archived", Type::Bool), opt("anchored_by", Type::Str), f("revision", Type::Str)]))]),
            // What a board draws (TASK-bc7772260435): the named fields after the
            // row's own, here the five a graph of the tasks asks for. Another
            // list of names is another set of keys, in the vocabulary's order.
            when("with --type task --fields scope,blocked_by,coordination,log_total,log_last", &[opt("corpus", Type::Str), f("total", Type::Num), f("shown", Type::Num), f("hidden", Type::Num), f("results", Type::Array(&[f("id", Type::Str), f("kind", Type::Str), f("status", Type::Str), f("state", Type::Str), f("title", Type::Str), f("created", Type::Str), f("archived", Type::Bool), opt("anchored_by", Type::Str), f("revision", Type::Str), f("scope", Type::Strings), f("blocked_by", Type::Strings), opt("coordination", Type::Str), f("log_total", Type::Num), opt("log_last", Type::Object(LOG_ENTRY))]))]),
        ],
        owner_task: None,
    },
    // After `find`, the filter, because it is the other half of the same
    // question asked in words (ADR-67f7abf3657e, ADR-62243a3a8ab5).
    CommandSpec {
        name: "recall",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "ranks what the corpus holds for a question put in words, each argument one formulation; informs and never binds, context is what binds",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: usize::MAX,
        positional_help: "<query>...",
        flags: &[
            flag("--task"),
            flag("--scope"),
            switch("--all"),
            switch("--peers"),
            flag("--limit"),
        ],
        refuses: &[
            refuses(ExitCode::Prerequisite, "no query and no --task: there is nothing to search for"),
            refuses(ExitCode::Generic, "--task beside a query, or --limit is not a number"),
            refuses(ExitCode::NotFound, "--task names no entity, or one that is not a task"),
            refuses(ExitCode::Generic, "--scope names nothing inside this repository"),
        ],
        notes: &[
            "each argument is one formulation: lowercased, split into terms, stripped of a fixed English stop-word list, capped at 64 distinct terms, and searched as an OR of quoted terms ranked by bm25 with the weights find uses; a formulation left empty finds nothing",
            "formulations are fused by reciprocal rank, k = 60, in integer arithmetic, ties broken by identifier, so two runs print one order",
            "--task <id> takes that task's title and done_criteria as the one formulation, identifiers removed",
            "--scope keeps the entities whose scope meets the path; --all reads the archive; --peers adds each declared peer's rows addressed <id>@<peer>; --limit sets the rows shown, 8 by default",
            "nothing it prints binds: the page opens saying so, every --json row carries binding: false, and under a claim the ADRs context already serves are listed apart and not ranked",
            "a superseded document is never served alone: a row the query found that a succession retired is replaced, once, by the accepted head of that succession, and the card names the retired document",
            "after the cards, RELATED lists apart and unranked the entities one written link away from the first five cards (supersedes, amends, blocked_by, about, references, or an identifier cited in prose), ordered by how many cards name them then by identifier; an edge never ranks anything",
            "it writes no file and no ref, and renews no claim",
        ],
        refuses_globals: &[],
        output: &[one(RECALL_OUT)],
        owner_task: None,
    },
    // After `find` and before `review`, which is where §4 puts it. Placing it
    // beside `graph` instead read as tidy and was wrong; `tests/skill.rs`
    // refused the commit until it moved (TASK-15336a0012d5).
    CommandSpec {
        name: "status",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "where am I: branch, claim, perimeter, queue, findings",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[switch("--remote"), switch("--peers")],
        // **One row, and measured rather than assumed** (TASK-106dccc7f71c,
        // TASK-78431b544d01). This verb takes no path, parses no value of its
        // own, and raises no refusal anywhere in `status.rs`: `--remote` reads
        // an unreachable origin as a warning and answers on the local plane,
        // which is the paragraph above. What is left is the one refusal the
        // parser performs for the whole surface, and the array was empty while
        // `ank status --zzz-not-a-flag` exited 1 — so the vacuous case §9 allows
        // turned out not to be the true one here after all.
        refuses: &[UNPARSEABLE_CALL],
        // `coordinates` stays false, and the flag does not change that: without
        // it `status` pays for no network at all, and with it an unreachable
        // origin is a warning and the local answer rather than a refusal. A
        // reader never fails for want of something to say (§2).
        notes: &[
            "--remote reads the claim refs from origin with ls-remote and never fetches; without it status describes the local plane only",
            "--peers adds every live claim of each declared peer to elsewhere, addressed <id>@<peer>, and counts the peer ADRs binding the perimeter; shown and never arbitrated",
        ],
        refuses_globals: &[],
        output: &[when("without --peers", STATUS_OUT), when("with --peers", STATUS_PEERS_OUT)],
        owner_task: None,
    },
    CommandSpec {
        name: "review",
        group: "shape the work",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "the ratification queue and the health of the corpus: what is proposed, who may ratify it, and which scopes have gone dead",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<path>]",
        flags: &[],
        refuses: &[
            OUTSIDE_THE_REPOSITORY,
            FINDINGS,
        ],
        // `review` shares `check`'s report and therefore its exit code, and for
        // a long time it said so nowhere: a caller reading 8 as "check found
        // something" met it from a verb whose page promised nothing of the
        // kind. Found while pinning the goldens for TASK-2c12b027f805.
        notes: &[
            "exit 8 means findings, as it does for check; a signal alone leaves it 0",
            "the signers are what signers: in .ank/config.yml declares, one row per key",
        ],
        refuses_globals: &[],
        output: &[one(&[f("proposed", Type::Array(&[f("id", Type::Str), f("title", Type::Str)])), f("signers", Type::Array(&[f("principal", Type::Str), f("keytype", Type::Str)])), f("live", Type::Array(&[f("id", Type::Str), f("title", Type::Str), f("files", Type::Num), opt("anchored_by", Type::Str)])), f("dead", Type::Num), f("faults", Type::Num), f("signals", Type::Num), f("unowed", Type::Num)])],
        owner_task: None,
    },
    CommandSpec {
        name: "accept",
        group: "shape the work",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: true,
        open_world: false,
        coordinates: true,
        summary: "promotes proposed ADRs or specs to accepted, one ratification tag at refs/ank/ratify/<id> each, signed where the repository signs; commits nothing, on any branch",
        subcommands: &[],
        kinds: &[],
        // As many ids as the caller names, each its own tag: the ref is
        // `refs/ank/ratify/<id>`, so two ratifications never share one.
        min_positionals: 1,
        max_positionals: usize::MAX,
        positional_help: "<id>...",
        // The one act on an anchor made before ADR-5e47007a75be: the tag and
        // the ref for a `ratify <id>` commit, signed by whoever runs it. And
        // the one act on a ref that already exists: a new tag over the scope
        // an accepted document now declares (ADR-bb9ccdba9be7).
        flags: &[switch("--reanchor"), switch("--rescope")],
        refuses: &[
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            // The one refusal on the workspace, and it carries the code a
            // missing prerequisite carries: it must hold before the tag,
            // because after it there is nothing to review and no gate left to
            // fail (ADR-3b6ba766a42e). Declared here so `ank help accept`
            // states it, and so no caller meets a 7 the page never promised.
            refuses(
                ExitCode::Prerequisite,
                "a tracked file outside .ank/ still cites the document this supersession retires",
            ),
            refuses(
                ExitCode::Environment,
                "the tag or the ref could not be written, or the push of refs/ank/ratify/<id> did not reach the remote; nothing is kept",
            ),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            refuses(
                ExitCode::Transition,
                "the document is already ratified: the promotion has happened, and the anchor names where",
            ),
            // #810: a ref a first `accept` left behind. One that ratifies the
            // file as it now reads is finished with that same tag instead.
            refuses(
                ExitCode::Transition,
                "refs/ank/ratify/<id> already exists and does not ratify the document as it now reads: the ref named, why, and the commands that clear it; nothing is written",
            ),
            refuses(
                ExitCode::Transition,
                "--reanchor over a document a ref already carries, one no commit ratified, or one whose file has moved from the anchor its commit records",
            ),
            refuses(
                ExitCode::Prerequisite,
                "--reanchor over a document whose ratify <id> commit this clone does not hold",
            ),
            // ADR-2e777475c4de: a refusal on the configuration and on the key
            // at hand, before anything is written.
            refuses(
                ExitCode::Prerequisite,
                "ratify.require_signature is true and git names no key to sign with, or one signers: does not declare or has retired: the key named, and nothing is written",
            ),
            refuses(
                ExitCode::Transition,
                "--rescope over a document that is not accepted, one no ref carries, one whose scope is the one ratified, or one whose constraint or body changed since its ratification; nothing is written",
            ),
        ],
        notes: &[
            "it is a human act, signed where the repository signs; it commits nothing, and the file lands with whoever's next change",
            "--reanchor moves an anchor made by a ratify <id> commit into a ref: the same anchor, a message naming that commit, a reading by whoever runs it; nothing in history is rewritten",
            "--rescope ratifies the scope an accepted ADR or spec now declares, after amend --scope/--drop-scope: a new tag replaces refs/ank/ratify/<id> with compare-and-swap, carrying the new anchor, the previous anchor and the previous scope; the identifier, the status and every citation stay",
            "a refs/ank/ratify/<id> this clone already holds that ratifies the document as it now reads, left by an accept that did not finish, is finished: that same tag pushed where origin lacks it and the file written, no new tag",
            "the citations of the retired document are re-pointed first: the refusal names every site with its line, is not suppressed by --quiet, and there is no flag around it",
            // The ref is the ratification, so a push that does not land is a
            // failure and the file is not written (ADR-af533e7a3e03).
            PUSH_FAILS,
        ],
        refuses_globals: &[],
        output: &[
            when("one id", ACCEPTED),
            when("several ids", &[f("accepted", Type::Array(ACCEPTED))]),
        ],
        owner_task: None,
    },
    // Between `accept` and `close`: §4's order, and beside the verb this one was
    // split from. `accept` records a reading as a consequence of ratifying, and
    // everything it cannot reach needs the act on its own.
    CommandSpec {
        name: "read",
        group: "shape the work",
        // The same answer `show` gives, and for the same reason: reading the
        // entity you hold is work on it, and working is what keeps the lock.
        renews: Renews::Named,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        // Nothing here touches a ref, a branch or a remote. The reading is a
        // field on the entity and the write is the store's, so this verb answers
        // on the files alone (ADR-9307e5d214a7).
        coordinates: false,
        summary: "records that a person read this entity and stands behind it",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[],
        refuses: &[
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            refuses(
                ExitCode::Generic,
                "a log entry: it is written once, and a reading would be a second write",
            ),
            ENTITY_MOVED,
        ],
        notes: &[
            "the reading names the identity in effect and the instant; nothing is signed, and nothing is refused on who is calling",
            "a second reading by the same actor is appended, because reading a document again is a different act",
        ],
        refuses_globals: &[],
        output: &[one(&[f("entity", Type::Str), f("kind", Type::Str), f("by", Type::Str), f("at", Type::Str), f("readings", Type::Num)])],
        owner_task: None,
    },
    // Beside `accept`, whose terms it is a human act on (ADR-0f4248812651):
    // the other way a proposal ends, anchored like the one that binds.
    CommandSpec {
        name: "reject",
        group: "shape the work",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: true,
        open_world: false,
        coordinates: true,
        summary: "turns a proposed ADR or spec down for good, with a mandatory --reason; one tag at refs/ank/reject/<id>, signed where the repository signs; commits nothing, on any branch",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[flag("--reason")],
        refuses: &[
            refuses(
                ExitCode::Generic,
                "no --reason: a proposal turned down with nothing said is one nobody can learn from",
            ),
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            refuses(
                ExitCode::Generic,
                "the id names a task or a log entry: only an ADR or a spec is proposed",
            ),
            refuses(
                ExitCode::Prerequisite,
                "the document is not proposed: an accepted, superseded or rejected one is past the point a proposal is turned down",
            ),
            refuses(
                ExitCode::Prerequisite,
                "ratify.require_signature is true and git names no key to sign with, or one signers: does not declare or has retired: the key named, and nothing is written",
            ),
            refuses(
                ExitCode::Environment,
                "the tag or the ref could not be written, or the push of refs/ank/reject/<id> did not reach the remote; nothing is kept",
            ),
        ],
        notes: &[
            "it is a human act on the terms of accept: a role that may not accept may not reject",
            "the reason is a log entry of the document, rejected: <reason>; the document stays readable, binds nobody and leaves the review queue",
            "a successor whose supersedes names a rejected document is ratified by accept and marks nothing superseded",
            PUSH_FAILS,
        ],
        refuses_globals: &[],
        output: &[one(&[f("id", Type::Str), f("kind", Type::Str), f("status", Type::Str), f("tag", Type::Str)])],
        owner_task: None,
    },
    CommandSpec {
        name: "close",
        group: "shape the work",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: true,
        open_world: false,
        coordinates: true,
        summary: "closes a task that will never be done; --reason is mandatory",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[flag("--reason")],
        refuses: &[
            refuses(
                ExitCode::Prerequisite,
                "no --reason: a closure nobody explained is one nobody can reopen",
            ),
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            NO_GIT,
            refuses(
                ExitCode::Transition,
                "the task is already closed or already done: neither is a state this verb moves out of",
            ),
        ],
        // The task is `closed` in the file whatever the remote did; the ref is
        // the claim this revokes, and `claim_revoked` above says whether there
        // was one.
        notes: &[PUSH_DEGRADES],
        refuses_globals: &[],
        output: &[one(&[f("task", Type::Str), f("status", Type::Str), f("claim_revoked", Type::Bool)])],
        owner_task: None,
    },
    CommandSpec {
        name: "amend",
        group: "shape the work",
        renews: Renews::Named,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "changes blocked_by, references, amends, enforced_by, scope, and a done_criteria no live claim freezes",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[
            multi("--blocked-by"),
            multi("--drop-blocked-by"),
            multi("--reference"),
            multi("--drop-reference"),
            multi("--amends"),
            multi("--drop-amends"),
            multi("--enforced-by"),
            multi("--drop-enforced-by"),
            multi("--scope"),
            multi("--drop-scope"),
            // Offered now, and it was `refused` here for as long as the verb
            // rejected it outright (TASK-84cfad83c308: help must not make an
            // offer the verb turns down). It stops being an offer the verb
            // rejects the moment the verb accepts it on state (§4).
            flag("--criteria"),
            flag("--method"),
        ],
        refuses: &[
            refuses(
                ExitCode::Transition,
                "--criteria while a live claim freezes the criterion; that case is a release",
            ),
            refuses(ExitCode::Prerequisite, "--method names no sibling skill this binary carries"),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            NO_GIT,
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
        ],
        notes: &[
            "adds and removes explicitly, never a replacement list, so nothing is dropped by being forgotten",
            "--criteria replaces the criterion outright, and leaves criteria_by where it stands",
            "--method replaces a task's method outright, on a done task too: nothing anchors a recommendation",
            "--reference and --drop-reference reach a spec's citations, on an accepted one too: the anchor covers its body and scope, not what it cites",
            "--amends and --drop-amends reach what an ADR amends, on an accepted one too: the anchor covers its constraint and scope, not what it amends",
            "--enforced-by and --drop-enforced-by reach what holds an ADR, on an accepted one too: the anchor covers its constraint and scope, not what enforces it",
        ],
        refuses_globals: &[],
        output: &[one(&[f("entity", Type::Str), f("amended", Type::Strings)])],
        owner_task: None,
    },
    CommandSpec {
        name: "attest",
        group: "shape the work",
        renews: Renews::Named,
        writes: Writes::Both,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: true,
        summary: "appends a proof to a finished task: the one write allowed after done",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[flag("--proof"), switch("--detached"), switch("--compact")],
        refuses: &[
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            // Which side of ADR-af533e7a3e03 this verb is on, said here so that
            // no caller has to infer it from what the verb happens to touch.
            // `claim` writes a ref too and degrades; this one has nothing left
            // over when the push fails, so it fails.
            refuses(
                ExitCode::Environment,
                "--detached and the remote unreachable: the ref is the whole product, and a proof no other clone can read is no proof",
            ),
            UNPARSEABLE_CALL,
            ENTITY_MOVED,
            refuses(
                ExitCode::Proof,
                "--proof in no readable form, or naming a type this act does not accept",
            ),
            refuses(
                ExitCode::Prerequisite,
                "the task is not finished: this is the one write allowed after done, and there is nothing yet to append to",
            ),
        ],
        notes: &[
            "--proof is <type>:<ref>; type is commit, human-review, assertion or test",
            "--detached records the proof in refs/ank/proof/<id> and writes no file, so a pipeline anchors a run without a commit",
            "a proof ref holds one attestation per type, criteria hash and identity: a second run of the same fact replaces the first",
            "--compact --detached rewrites a proof ref written before that rule to one entry per fact, adds nothing, and pushes that one ref",
            // The class, beside the refusal that names the path it applies on.
            // The refusal says `--detached and the remote unreachable`; this
            // says what that costs, in the same words every other verb uses.
            PUSH_FAILS,
        ],
        refuses_globals: &[],
        output: &[one(&[f("task", Type::Str), f("appended", Type::Object(&[f("type", Type::Str), f("ref", Type::Str)])), f("proofs", Type::Num)]), when("compacting, `ank attest <id> --compact --detached`", &[f("task", Type::Str), f("detached_proofs", Type::Num), f("removed", Type::Num)])],
        owner_task: None,
    },
    // After `attest` and before `graph`: §4's order, and the last gap in it.
    // `tests/skill.rs` is what holds this to §4 rather than to memory.
    CommandSpec {
        name: "edit",
        group: "keep the corpus honest",
        renews: Renews::Named,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "changes the content field named, or opens the entity in $EDITOR",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<id>",
        flags: &[flag("--title"), flag("--body"), flag("--constraint")],
        refuses: &[
            refuses(ExitCode::Environment, "$EDITOR is unset with no field named, and there is no editor to open"),
            refuses(ExitCode::Generic, "a field named is not one the addressed kind carries"),
            ENTITY_MOVED,
            refuses(ExitCode::NotFound, "no such entity, or the prefix matches more than one"),
            refuses(
                ExitCode::Transition,
                "a field something else has anchored: the criterion a live claim froze, or the constraint and scope a ratification commit holds",
            ),
        ],
        notes: &[
            "a named field writes only what is named and never opens an editor; with none, $EDITOR opens on the whole entity",
            "--body - reads the body from stdin, so a long one needs no shell quoting",
            "the refusals are the editor path's, unchanged: a field a live claim has frozen is refused the same way on both",
            "$EDITOR is a command line run through sh, not a program name",
            "a GUI editor needs its wait flag, or it returns before you have typed and the file is written back unedited",
        ],
        refuses_globals: &[],
        output: &[one(&[f("entity", Type::Str), f("changed", Type::Strings), f("version", Type::Num)])],
        owner_task: None,
    },
    CommandSpec {
        name: "graph",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "the blocked_by DAG in readable text, indented under what blocks it",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<path>]",
        flags: &[switch("--all")],
        refuses: &[OUTSIDE_THE_REPOSITORY],
        notes: &[
            "draws what is not finished, and the finished tasks that block it; --all draws the whole DAG, every done and closed task included",
            "--json narrows the same way: tasks and edges are those of the tasks drawn",
        ],
        refuses_globals: &[],
        output: &[one(&[f("path", Type::Str), f("tasks", Type::Array(&[f("id", Type::Str), f("short", Type::Str), f("status", Type::Str), f("title", Type::Str)])), f("edges", Type::Array(&[f("task", Type::Str), f("blocked_by", Type::Str)]))])],
        owner_task: None,
    },
    CommandSpec {
        name: "scope",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "what covers a path: the constraints that bind it, the specifications that govern it, and the tasks that touch it",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 1,
        positional_help: "<path>",
        flags: &[],
        refuses: &[
            refuses(ExitCode::Generic, "no path given, and this verb answers about one"),
            OUTSIDE_THE_REPOSITORY,
        ],
        notes: &[
            "reads the declared peers as context does: an ADR a peer binds this path with is listed among the ADR as <id>@<peer>",
            "a scope entry, and a verifier's inputs, is a glob: * and ? within a name, ** across directories, {a,b} for alternatives, an empty one being the bare name, so go.mod{,.jinja} covers go.mod and go.mod.jinja, and [ab] for one character of a class, a bracket group also covering the path it spells, so app/[id]/** covers the directory named [id]",
            "a backslash in a scope is a separator and never an escape, stored as /",
        ],
        refuses_globals: &[],
        output: &[one(&[f("path", Type::Str), f("total", Type::Num), f("adr", Type::Array(ROW)), f("specs", Type::Array(ROW)), f("tasks", Type::Array(ROW))])],
        owner_task: None,
    },
    // Beside `graph` and `scope`, which is the neighbourhood §4 puts it in: the
    // verbs that answer *what is here* rather than change it. A reader that
    // also acts does not become a different kind of verb -- what it acts
    // through is `claim`, `log` and `done`, run as a shell would run them
    // (ADR-8bd76e8d7c4e).
    CommandSpec {
        name: "tui",
        group: "look around",
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        // It runs the CLI, and the CLI checks git per verb (ADR-9307e5d214a7).
        // Requiring it here would refuse a reader over a corpus that four
        // read-only verbs answer about perfectly well.
        coordinates: false,
        summary: "a full-screen reader over this corpus: every entity with its status, a body whole, what binds it, who holds what, and the blocked_by graph",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[],
        refuses: &[refuses(
            ExitCode::Environment,
            "no terminal on stdin and stdout: a screen cannot be drawn into a pipe",
        ),
            UNPARSEABLE_CALL,
        ],
        notes: &[
            // "and writes nothing" stood here for as long as the reader only
            // read, and stopped being true the day claim, log, release, done and
            // amend became reachable from a selected entity (TASK-b50b340c0bb1).
            // A help line narrower than the binary is read as the binary
            // refusing, which is the failure §9 exists to prevent.
            "it reaches the corpus only by running this binary with --json, and writes nothing on its own",
            // "a short word and Enter" stood here while the reader took a line,
            // and stopped being true when input became a keystroke
            // (ADR-ac6be1ebe9aa); TASK-1a415107fd56 gave the writing verbs
            // their own letters too. A help line narrower or wider than the
            // binary is read as the binary refusing, which is the failure §9
            // exists to prevent.
            "every command is one key; ? lists them, q leaves",
            // Said in the table so that every surface reading it says it
            // before the call (GitHub #781): through `ank mcp` the child has
            // a pipe for stdin and stdout, and refuses at exit 9.
            "it needs a terminal on stdin and stdout, and refuses at exit 9 without one, through ank mcp included",
            // **Six names stood here, and the sentence under them was true of
            // six** (TASK-a836fdb2fca2). It said the verbs *act on the entity
            // the focused panel names*, which is how the writing half works and
            // is false of `ank new`, whose first positional is a kind, and of
            // `ank config`, which names no entity at all. A note true of most
            // of a list is a note the list cannot be held to, so this one is
            // stated over the whole of them: what is true of every verb the
            // reader spells is that none of them writes unconfirmed
            // (ADR-ac6be1ebe9aa).
            //
            // **The names are §4's own order, and they are measured rather
            // than remembered.** `crates/ank-tui` reads this note back through
            // the binary and holds the list to its own key table, so a verb
            // added to the reader and not to this line is a red suite instead
            // of a help page that is short one verb. That check parses the
            // names off the front: everything between "are " and the `;` is
            // the list, separated by ", " and " and ".
            "the verbs it spells are claim, log, done, release, new, accept, read, close, amend, attest, edit and config; none of them writes until the command line it composed is on the screen and confirmed",
            "--json answers the opening frame as data and opens no session",
        ],
        refuses_globals: &[],
        output: &[one(TUI_OUT)],
        owner_task: None,
    },
    // After `tui`, which is the order §4 puts them in and the neighbourhood
    // both belong to: a surface that answers *what is here* to a caller who
    // cannot type the verbs themselves. `tui` serves the human at a terminal,
    // this one serves the client with no shell at all. Neither becomes a
    // different kind of verb by having a client, because what they act through
    // is `claim`, `log` and `done`, run as a shell would run them
    // (ADR-fd98f4bc6dea, ADR-8bd76e8d7c4e).
    CommandSpec {
        name: "mcp",
        group: "look around",
        // The server renews nothing. A call that renews a lease renews it
        // because the CLI ran the holder's verb against the held task in the
        // child, which is the one place the rule is applied (ADR-0bb7ea8991bc);
        // a client that left a session open all night has done no work.
        renews: Renews::Never,
        writes: Writes::Both,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        // It runs this binary per call, and the CLI checks git per verb
        // (ADR-9307e5d214a7). Requiring it here would refuse the server before
        // a client had asked anything, over a corpus the read-only half of the
        // surface answers about perfectly well.
        coordinates: false,
        summary: "every verb of this table as a tool, over MCP on stdio, for a client that has no shell",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[],
        refuses: &[refuses(
            ExitCode::Environment,
            "this binary cannot find itself on disk, and every call is a run of it",
        ),
            UNPARSEABLE_CALL,
        ],
        notes: &[
            "JSON-RPC on stdio, one message per line: initialize, tools/list, tools/call, ping",
            // GitHub #781: called as a tool, it starts a second server on an
            // empty stdin, which answers nothing and exits 0.
            "it is the server itself: called as one of its own tools it starts a second server on an empty stdin, which answers nothing",
            "every verb of this table is a tool, generated from it: no curated subset, and no second list kept in step by review",
            "a call runs `ank <verb> --repo <corpus> --json` as a child, so every refusal is the one this binary gives, carrying its exit code",
            "one process speaks for one corpus, the one --repo addressed at startup",
            "--json names what this surface already is, and changes nothing",
        ],
        refuses_globals: &[],
        // **No `--json` document leaves this verb, and the empty list is the
        // answer rather than a verb that forgot to give one.** What leaves the
        // process is JSON-RPC, one message per line, and the contract for that
        // shape is MCP's own -- the documents ADR-6fd69efb629c governs are the
        // ones the *children* return, each already declared by the verb that
        // returns it and carried through untouched.
        output: &[],
        owner_task: None,
    },
    // After `mcp`, which is §4's order, and in the same group for the reason §4
    // gives when it says both are verbs for the reason `tui` is one: every
    // route carries one executable (ADR-1ea31c2f3c5a), so a surface that is not
    // a verb is a surface that has to arrive beside the binary.
    //
    // **It is grouped with the verbs that look and never with the verbs that
    // act, and that is the honest place for it.** It changes no entity, takes
    // no claim and answers no question; what it leaves behind is a cache the
    // next `ank` finds warm. A reader scanning `ank help` for the thing that
    // makes a listing fast reads this group.
    CommandSpec {
        name: "watch",
        group: "look around",
        // It takes no claim, holds none on anybody's behalf and renews none
        // (ADR-4b45f344344f, §4). A lease is renewed by working, and this
        // process does not work on a task -- it warms an index
        // (ADR-0bb7ea8991bc).
        renews: Renews::Never,
        writes: Writes::Refs,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        // **False, and this is the one verb where that is not about cost.**
        // `coordinates` makes the foundation check git in *the checkout's*
        // corpus, and this verb has no such corpus: what it watches is what the
        // reader declared outside every repository, so there is nothing here
        // for the check to be about. git is asked per declared checkout, and a
        // checkout whose git will not answer costs a line and the next poll,
        // because nothing depends on this process.
        coordinates: false,
        summary: "keeps the corpora you declared warm, so the ank you run answers sooner; it answers no verb and nothing depends on it",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        // Exactly the four §4 lists, and the shape of that list is the
        // decision rather than an omission: not one of them asks the watcher a
        // question about a corpus. A caller that wants an answer runs the CLI,
        // which is what keeps this from being a second dispatch path -- and it
        // is why being started by a verb leaves "it answers no verb" intact.
        flags: &[
            switch("--list"),
            switch("--once"),
            flag("--interval"),
            switch("--where"),
        ],
        refuses: &[
            refuses(
                ExitCode::Environment,
                "no home directory in the environment, so there is nowhere to declare a corpus",
            ),
            refuses(
                ExitCode::Environment,
                "the declaration does not exist, names a schema this build does not read, or is not YAML",
            ),
            refuses(
                ExitCode::Environment,
                "a declared directory holds no .ank/, or holds a corpus filed under another identity: nothing looks for one elsewhere",
            ),
            refuses(
                ExitCode::Environment,
                "--interval is not a number of milliseconds, or is 0, which would spin rather than watch",
            ),
            refuses(
                ExitCode::Generic,
                "--repo or --worktree: each addresses one corpus, and this verb warms the corpora you declared",
            ),
        ],
        notes: &[
            "watch.yml in this reader's configuration directory says which corpora to keep warm, and --where prints where that is; started inside a checkout, it adds that one checkout first, and --list writes nothing",
            "a running watcher re-reads watch.yml when it changes, and a declaration that stops resolving leaves the last one in force",
            "the only things it writes into a repository are that repository's own index and a mirror of refs/ank/claims/* under refs/ank/watch/<remote>/claims/, the claims and nothing else; it moves no branch, no tag and no claim of yours",
            "a change it sees becomes a line on events.jsonl beside watch.yml, saying which corpus moved and what kind of change it was, and never what to do about it",
            "every verb behaves the same with it stopped, its absence is never an error, and no route makes running it a condition of using ank",
            "--json changes nothing: what a program follows is events.jsonl, whose shape is the event stream's own",
        ],
        // **The two globals that address a corpus are refused rather than
        // ignored**, and §9 is why it is a refusal and not a silence: a name
        // the verb rejects by design may not be offered, and a name that is
        // offered has to do something. `--repo` and `--worktree` do nothing
        // here, because what this verb watches is what the reader declared in
        // watch.yml -- so a caller who typed `ank watch --repo <tree>` would
        // have addressed a corpus that is not being watched and been told
        // nothing. That is the discovery ADR-4b45f344344f refuses, reached from
        // the caller's side instead of the filesystem's.
        refuses_globals: &["--repo", "--worktree"],
        // **No `--json` document leaves this verb either, and the empty list is
        // the answer rather than a verb that forgot to give one.** `--list`
        // prints a listing for a person reading a log, and the document a
        // program wanted is `events.jsonl` -- written by this process, followed
        // by anyone, and already declared where both ends of it read it.
        output: &[],
        owner_task: None,
    },
    CommandSpec {
        name: "check",
        group: "keep the corpus honest",
        renews: Renews::Never,
        writes: Writes::Refs,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        // A verb called `check` reads as read-only, and this one writes: it is
        // the only command that prunes (§7). An agent ran it in a loop on that
        // assumption and read `pruned refs/ank/claims/...` back. The page is
        // where a caller finds out, before scripting around it.
        summary: "the mechanical invariants: parse, round-trip, references, frozen fields, orphaned claims; prunes the claim refs it finds stale, so it writes",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<path>]",
        // The command a folded signal names (ADR-df1035934387): a flag on the
        // verb that folded, and no new surface (ADR-67f7abf3657e). Long form
        // only: §4 gives `-k` to nothing.
        // --peers is the fourth verb ADR-67f7abf3657e gives the flag to.
        // --all is the listing before ADR-61c273118d97, and adds no surface
        // beyond a switch on the verb that hides (ADR-67f7abf3657e).
        // --strict is ADR-55460a57353a's one-off gate: every signal a fault
        // for the run, and nothing written.
        flags: &[
            flag("--kind"),
            switch("--peers"),
            switch("--all"),
            switch("--strict"),
        ],
        refuses: &[
            OUTSIDE_THE_REPOSITORY,
            FINDINGS,
            refuses(
                ExitCode::Prerequisite,
                "--kind names a word no rule of check answers to; the refusal lists the ones it does",
            ),
        ],
        notes: &[
            "exit 8 means findings; a signal alone leaves it 0",
            "the only verb that prunes refs/ank/claims: orphans, and completion refs whose task is done or closed on the default branch",
            "a signal kind firing on more entities than the smaller of 20 and five percent of the hot corpus, and on more than five, is reported once for the corpus, naming five and the command that lists the rest; a fault never is",
            "--kind <kind> lists the findings of that kind alone, one per entity and never folded; the exit code stays the whole corpus's",
            "by default check lists every fault and every owed signal, then one line counting the signals that owe nothing; --all lists every finding, --kind every finding of its kind, and --json every finding with owed on each; the exit code is the same in every case",
            "a signal is owed when its subject is unsettled work -- an open or in_progress task, a proposed ADR or spec, a task a live claim holds -- or when it names the command that clears it; a burst is owed while one entity it counts is unsettled; a fault always is",
            "a declared peer that cannot be read is a signal; --peers makes it a fault, for the CI job that checks the sibling out, and changes nothing else: a peer task its default branch does not hold yet stays what check says it is",
            "check.severity.<kind>: fault in config.yml reports every finding of that kind as a fault raised by the repository; only a kind check reports as a signal may be raised, and nothing lowers a fault",
            "--strict reports every signal as a fault for that run, and writes nothing: no claim ref is pruned and no remote repaired",
        ],
        refuses_globals: &[],
        output: &[one(CHECK_OUT)],
        owner_task: None,
    },
    // After `check`, which is the verb that names it: a corpus still holding
    // the previous log directory is a `check` signal, and this is the command
    // that signal prints (§4).
    CommandSpec {
        name: "migrate",
        group: "keep the corpus honest",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: true,
        open_world: false,
        coordinates: false,
        summary: "rewrites the previous log directory as entries, one entity per entry, and removes what it read",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[],
        refuses: &[refuses(
            ExitCode::Generic,
            "a log file the grammar refuses, or one whose entity is not in the corpus: named, and nothing is written",
        )],
        notes: &[
            "the entry count is asserted equal before and after, and every message is read back and compared",
            "it writes files and never commits: review with git status .ank",
        ],
        refuses_globals: &[],
        output: &[one(&[f("files", Type::Num), f("entries", Type::Num), f("created", Type::Num)])],
        owner_task: None,
    },
    // Beside `migrate`, the other verb that moves corpus files and commits
    // nothing: what it moves is chosen by ADR-467ce7e9cda1, and the move lands by
    // pull request like a ratification (TASK-97fd1992567a).
    CommandSpec {
        name: "archive",
        group: "keep the corpus honest",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: true,
        open_world: false,
        coordinates: false,
        summary: "moves what is cold into .ank/archive/entities/: superseded documents, and every entry whose subject is cold",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[switch("--dry-run")],
        refuses: &[refuses(
            ExitCode::Generic,
            "an entity the archive already holds: a move never chooses between two copies",
        )],
        notes: &[
            "an entry is cold with its subject: a superseded document, a task done or closed in this tree, or an entity already archived",
            "done and close archive the entries of the task they end, so this verb moves what predates that and what supersession retires",
            "a task is never moved, and an archived file is never rewritten: check verifies it by digest",
            "--dry-run prints the same list and moves nothing",
            "it writes files and never commits: git add -A .ank, commit, and land it by pull request",
        ],
        refuses_globals: &[],
        output: &[one(&[f("moved", Type::Strings), f("dry_run", Type::Bool)])],
        owner_task: None,
    },
    // After `check` and before `init`: §4's order. It sits beside the verb
    // that writes `config.yml` in the first place, which is the reading §9
    // states -- what `init` writes, `config` maintains.
    CommandSpec {
        name: "config",
        group: "set up a repository",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "reads and writes .ank/config.yml: the key alone reads, a value writes, --unset removes",
        subcommands: &[],
        kinds: &[],
        min_positionals: 1,
        max_positionals: 2,
        positional_help: "<key> [<value>]",
        flags: &[switch("--unset"), switch("--user"), switch("--list")],
        refuses: &[
            refuses(
                ExitCode::Generic,
                "a key the parser does not know, or a value in a form the surgery cannot edit safely",
            ),
            refuses(ExitCode::Generic, "--list beside a key, a value or --unset"),
            refuses(ExitCode::Prerequisite, "verifiers.<name>.timeout, .default or .inputs on a verifier that is not declared"),
        ],
        notes: &[
            CONFIG_KEYS_NOTE,
            "a resolved default prints marked as one; --json carries value and source as separate fields",
            "--list prints every key ank config reads, each declared verifier's and peer's included, with its value in force; under --json each entry carries value as a string and typed, the value in the JSON type its type names: integer, boolean, string or list",
            "--unset verifiers.<name> removes a whole verifier, and the default mark with it, which is what makes declaring one reversible",
            "verifiers.<name>.default true marks a verifier for ank new task to write into every task it creates",
            "--user reads and writes the reader's corpora.yml instead: corpora.<identity>, and peers.<identity>.<name>, which overrides for this reader the path the corpus <identity> declares for its peer <name>, and never touches config.yml",
            "a binding across corpora needs both declarations: the governing corpus names the governed one in its scope, <peer>:<glob> through its own peers.<peer>, and the governed corpus declares the governing one in peers.<name> to read it",
        ],
        refuses_globals: &[],
        output: &[when("reading, `ank config <key>`", &[f("key", Type::Str), opt("value", Type::Str), f("source", Type::Str), f("type", Type::Str), opt("typed", Type::Any)]), when("listing, `ank config --list`", &[f("entries", Type::Array(&[f("key", Type::Str), opt("value", Type::Str), f("source", Type::Str), f("type", Type::Str), opt("typed", Type::Any)]))]), when("writing, `ank config <key> <value>`", &[f("key", Type::Str), opt("previous", Type::Str), opt("value", Type::Str), f("changed", Type::Bool)])],
        owner_task: None,
    },
    // After `config` and before `init`: §4's order. It writes one block of the
    // file `config` maintains, the block `config` refuses (ADR-5c6db7a161b8).
    // Its flags are the verb's and not a subcommand's, as `new`'s are; a flag a
    // subcommand has no use for is refused by name rather than dropped.
    CommandSpec {
        name: "signers",
        group: "set up a repository",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "writes who may ratify under signers: in .ank/config.yml: add declares a key, retire dates it, remove deletes it, migrate moves a former .ank/allowed_signers there",
        subcommands: &["add", "retire", "remove", "migrate"],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<key>]",
        flags: &[
            flag("--key"),
            flag("--principal"),
            flag("--note"),
            flag("--date"),
        ],
        refuses: &[
            refuses(ExitCode::Transition, "add: the key is already declared, under whichever principal: named, and nothing is written"),
            refuses(ExitCode::Prerequisite, "add: no --key and git names no user.signingkey, or no --principal and git names no user.email"),
            refuses(ExitCode::Prerequisite, "retire and remove: no <key> to act on"),
            refuses(ExitCode::Generic, "retire and remove: signers: declares no key matching <key>"),
            refuses(ExitCode::Generic, "a --date that is not YYYY-MM-DD, a key that is not '<keytype> <key>', or a flag the subcommand has no use for"),
            refuses(ExitCode::Prerequisite, "migrate: no .ank/allowed_signers to migrate"),
            refuses(
                ExitCode::Generic,
                "migrate: a line the block cannot carry, an option other than valid-before among them, or keys to add beside a signers: block already written: named, and nothing is written",
            ),
        ],
        notes: &[
            "declaring who may ratify is a trust act: the skills reserve it to a human, as they reserve accept",
            "add declares the key user.signingkey names under the principal user.email names; --key <file> reads a public key file, or takes '<keytype> <key>' as written, --principal and --note override the rest",
            "retire <key> sets valid_before, today in UTC or --date YYYY-MM-DD: the key ratifies nothing committed from that day, and what it signed before stays verified",
            "remove <key> deletes the key, the act for a compromised one: every ratification it signed becomes a fault in check",
            "<key> is '<keytype> <key>' or the key alone, as signers: declares it",
            "migrate keeps each comment above a key, and the comment after it, as that key's note, carries valid-before as valid_before, and deletes the file",
            "each writes only the lines of its change: comments, order and quoting elsewhere in config.yml are left as they were",
            "it writes files and never commits: review with git diff .ank",
        ],
        refuses_globals: &[],
        output: &[
            when("add, retire, remove", &[f("action", Type::Str), f("principal", Type::Str), f("key", Type::Str), opt("valid_before", Type::Str)]),
            when("migrate", &[f("principals", Type::Num), f("keys", Type::Num), f("removed", Type::Str)]),
        ],
        owner_task: None,
    },
    CommandSpec {
        name: "init",
        group: "set up a repository",
        renews: Renews::Never,
        writes: Writes::Files,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        coordinates: true,
        summary: "creates .ank/ here or at <path>, writes config.yml, adds the refs/ank/* refspec once origin exists; refuses --repo",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<path>]",
        flags: &[flag("--at")],
        refuses: &[refuses(
            ExitCode::Generic,
            "--repo: it names a repository that exists, and this verb makes one; the target is positional",
        ),
            NO_GIT,
        ],
        notes: &[
            "a target elsewhere is ank init <path>; with no argument it initialises the current directory",
            "--at <path> puts the corpus outside this tree and declares it, so the tree gains no file",
            "a checkout with a commit is added to watch.yml, so ank watch keeps it warm; ANK_WATCH_DECLARE=off writes nothing there, and init never fails for it",
            // TASK-623d80886c2f: the refspec is skipped while origin has no
            // URL, so that `git remote add origin` still works, and the gap is
            // then reported rather than left silent.
            "with no remote named origin the refspec is not added and init says so; once origin exists, status and check report it missing and ank init adds it",
            // It adds the refspec that will carry `refs/ank/*` and pushes
            // nothing over it: the summary naming a refspec is the strongest
            // reason a caller would guess otherwise.
            PUSH_NONE,
        ],
        refuses_globals: &["--repo"],
        output: &[one(&[f("created", Type::Strings), f("wrote", Type::Strings), f("added", Type::Strings), f("changed", Type::Bool)])],
        owner_task: None,
    },
    // After `init` and before `help`, which is §4's order, and in their group
    // for the reason both are there: what it answers about is the binary and
    // what arrives with it, before any corpus is involved (ADR-e1d750884b82).
    CommandSpec {
        name: "skills",
        group: "set up a repository",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        // It reads no corpus and asks git nothing: the skills were read into
        // the binary at build time, and the installers run this verb straight
        // after unpacking, wherever the person happens to be.
        coordinates: false,
        summary: "the skills this binary carries, one line each, and in a corpus how often each sibling is designated and fires; a name prints that skill whole; --install writes them to a directory and hands it to npx skills add",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 1,
        positional_help: "[<name>]",
        flags: &[switch("--install")],
        refuses: &[
            refuses(
                ExitCode::Generic,
                "--json with --install, which returns no document: npx writes to the same stdout",
            ),
            refuses(
                ExitCode::Environment,
                "--install, and the temporary directory cannot be created or written",
            ),
            refuses(
                ExitCode::Environment,
                "--install, and the npx found on PATH cannot be started",
            ),
            refuses(
                ExitCode::Prerequisite,
                "a name the binary carries no skill under; the refusal names the ones it does",
            ),
            refuses(ExitCode::Generic, "a name with --install, which writes the stub alone"),
        ],
        notes: &[
            "each line is a skill's name, the revision its file declares, and its description; a build with no skill/ to read carries none and says so in one line",
            "run in a corpus, a METHODS section follows with one line per sibling: designated, the tasks naming it as method; fired, those of them carrying its method entry; undesignated, its entries on tasks naming no method",
            "outside a corpus it prints the catalogue and no counts, and --json says counted: false",
            "ank skills <name> prints the body of one skill, by its frontmatter name or without the ank- prefix: ank skills ank is the contract, ank skills tdd the method; it reads no corpus",
            "where the contract lists verbs it prints the lines ank help prints for them, and it names ank-herdr only where HC_TERMINAL_ID is set",
            "--install writes a new directory under the temporary directory holding ank/SKILL.md, the stub naming ank skills ank and nothing else, and runs npx skills add <that directory> with npm_config_yes set",
            "without npx on PATH it prints the directory it wrote and the command to run, and exits 0",
            "an npx that fails is this verb failing: it exits with npx's own code, and npx's output is the reason",
            "it never reads standard input and never asks: the flag given is the consent",
        ],
        refuses_globals: &[],
        // **The catalogue and the counts, as data** (ADR-a8f9c603a0e7). The
        // verb had no document while its answer was a listing for a person;
        // the counts are what a program asks for, and the `skills` tool of
        // `ank mcp`, which always passes `--json`, was refused until this shape
        // existed. `--install` keeps having none: what it produces is a
        // directory and npx's own run on the same stdout, so `--json` beside it
        // is refused above.
        output: &[when("no name", SKILLS_OUT), when("a name", SKILL_OUT)],
        owner_task: None,
    },
    // After `skills` and before `update`, which is §4's order, and in their
    // group for their reason: what it installs is this binary, into the agent's
    // own configuration, before any corpus is involved (ADR-67f7abf3657e).
    CommandSpec {
        name: "hooks",
        group: "set up a repository",
        renews: Renews::Never,
        // `nothing`, because the domain of the field is the corpus: what install
        // and remove write is the agent's user-level settings file, outside
        // every repository, the way `skills --install` writes a directory
        // elsewhere (ADR-43cbb20dcbf1).
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: false,
        // It resolves no corpus to install or remove, and asks git nothing.
        coordinates: false,
        summary: "installs into an agent harness's user-level settings the entries that call ank hooks run at its events, removes exactly them, runs them, and says which are installed and which guard levels are in force",
        subcommands: &["install", "remove", "run", "status"],
        kinds: &[],
        // `status` names no agent: it answers for every one.
        min_positionals: 0,
        max_positionals: 2,
        positional_help: "[<agent>] [<event>]",
        flags: &[],
        refuses: &[
            refuses(
                ExitCode::Generic,
                "install or remove without an agent, or naming one this version does not install for: claude is the one it installs for, and generic is wired by hand",
            ),
            refuses(
                ExitCode::Generic,
                "install or remove with an event, which they take none of: they write every event's entry",
            ),
            refuses(
                ExitCode::Generic,
                "status with an argument: it answers for every agent install knows",
            ),
            refuses(
                ExitCode::Generic,
                "--json with run, which returns no document: what it prints is the harness's",
            ),
            refuses(
                ExitCode::Prerequisite,
                "a settings file that is not a JSON object, or whose hooks, or an event under it, is not the object and array the harness reads: it is named and left alone",
            ),
            refuses(
                ExitCode::Environment,
                "the settings file cannot be read or written, or neither CLAUDE_CONFIG_DIR nor a home directory names where it lives",
            ),
            UNPARSEABLE_CALL,
        ],
        notes: &[
            "the agents: claude, which install and remove write the settings of, and generic, the hook protocol itself, which any harness wires by hand to ank hooks run generic <event> as docs/integrating.md shows",
            "claude's file is settings.json in CLAUDE_CONFIG_DIR, or in .claude under the home directory when it is unset or empty",
            "install adds one SessionStart entry running <this binary> hooks run claude session-start and one PreToolUse entry running <this binary> hooks run claude pre-tool-use, by the absolute path of the binary that installed them; no script file is written",
            "install changes no byte it did not add: a second install leaves the file byte-identical, and an entry naming another path to ank is replaced",
            "remove takes out exactly the entries install wrote, and gives the file back byte-identical to what the first install found",
            "run is silent and exits 0 outside a corpus, and an error of its own lets the tool call through rather than blocking the harness",
            "status lists every agent install knows, whether its entries are installed, the binary they call and whether it is this one, then guard.corpus and guard.edit as the corpus declares them and as in force after ANK_GUARD_CORPUS and ANK_GUARD_EDIT; it writes nothing",
        ],
        refuses_globals: &[],
        output: &[
            when("installing or removing, `ank hooks install|remove <agent>`", HOOKS_OUT),
            when("reading, `ank hooks status`", HOOKS_STATUS_OUT),
        ],
        owner_task: None,
    },
    // After `skills` and before `help`, which is §4's order, and in their group
    // for their reason: what it answers about is this binary, before any corpus
    // is involved (ADR-35a57bfe4cde).
    CommandSpec {
        name: "update",
        group: "set up a repository",
        renews: Renews::Never,
        // `refs`, and only inside a corpus: before anything about releases it
        // restores the ratification refs whose tag the entity file's anchor
        // still names (ADR-5e47007a75be, TASK-6e3f8f0049e9). Local, and it
        // installs nothing, which is what ADR-35a57bfe4cde asks of it.
        writes: Writes::Refs,
        outside: crate::writes::Outside::Files,
        destructive: false,
        open_world: true,
        // It coordinates nothing: the one git it runs for releases asks a
        // repository somewhere else which exist, and that needs no repository
        // here, let alone a signing-capable git.
        coordinates: false,
        summary: "replaces this binary with a published release through the route that placed it; --check reports the running and the latest version and installs nothing",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 0,
        positional_help: "",
        flags: &[switch("--check"), flag("--version")],
        refuses: &[
            refuses(
                ExitCode::Environment,
                "the release repository cannot be read: it is named, with the git ls-remote that failed",
            ),
            refuses(
                ExitCode::Environment,
                "git is not on PATH, which is how the latest release is read; or the route's brew, scoop, curl, sh or powershell is not",
            ),
            refuses(
                ExitCode::Prerequisite,
                "the running binary is in the Nix store, which is immutable: it installs nothing and names nix profile upgrade ank",
            ),
            refuses(
                ExitCode::Prerequisite,
                "the running binary is inside the npm package, which no longer carries ank: it installs nothing, names the routes that do and npm uninstall -g @haksolot/ank",
            ),
            refuses(
                ExitCode::Prerequisite,
                "the running binary is under a cargo target directory, which no route placed: cargo build replaces it",
            ),
            refuses(
                ExitCode::Environment,
                "the route exited 0 and the binary at the running executable's path is missing or does not answer --version: it is named, with the command that installs it again",
            ),
            refuses(
                ExitCode::Generic,
                "--version with --check, which reports the latest release and installs none",
            ),
            refuses(
                ExitCode::Generic,
                "--version that is not MAJOR.MINOR.PATCH, with or without a leading v",
            ),
            refuses(
                ExitCode::Generic,
                "--version on a binary brew or scoop placed, which installs the release its formula or manifest carries: it names brew upgrade or scoop update",
            ),
            refuses(
                ExitCode::Generic,
                "--json without --check, which returns no document: the route writes to the same stdout",
            ),
        ],
        notes: &[
            "inside a corpus, first and with or without --check: restores each refs/ank/ratify/<id> whose entity file's anchor names a tag this repository holds, no ref points at, and whose subject is ratify <id>; local, one line per ref restored",
            "the latest release is the highest tag of the exact form vMAJOR.MINOR.PATCH that git ls-remote --tags --refs lists, compared per component as numbers; any other tag is ignored",
            "the repository asked is https://github.com/haksolot/ank, or the one ANK_UPDATE_REPOSITORY names, a mirror included",
            "--check exits 0 whether or not a newer release exists, since 8 is check's: the answer is what it prints, and newer under --json",
            "it is the only verb that reaches the network for this question: no other verb checks for a newer release or announces one",
            "the running version is the one ank --version prints first; at or above the latest release nothing is installed, and --version installs the release it names, older included",
            "the route is read from where the running binary is, and no process is started to decide it",
            "a binary under a Homebrew prefix (Cellar/ank/<version>) runs brew upgrade haksolot/ank/ank; one under a Scoop apps directory (apps/ank/<version>) runs scoop update ank; each installs the release its formula or manifest carries",
            "a binary in the Nix store installs nothing, the store being immutable, and names nix profile upgrade ank; one inside a node_modules/@haksolot/ank tree installs nothing, since npm no longer carries ank, and names the install.sh, install.ps1, Homebrew, Scoop and Nix routes and npm uninstall -g @haksolot/ank",
            "any other released binary runs install.sh piped from its raw URL, or install.ps1 on Windows, with --version, the directory of the running executable and --no-welcome",
            "it never downloads or unpacks an archive itself, and exits with the route's own code when the route fails",
            "on Windows, on the installer route, the running executable is renamed aside before the route writes, and put back if the route fails having written none",
            "after the route exits 0 it runs the installed binary with --version, exits 9 when it is missing or does not answer, and names ank skills --install in one line when the skill revision changed; it never runs it",
        ],
        refuses_globals: &[],
        output: &[one(UPDATE_CHECK_OUT)],
        owner_task: None,
    },
    CommandSpec {
        name: "help",
        group: "set up a repository",
        renews: Renews::Never,
        writes: Writes::Nothing,
        outside: crate::writes::Outside::Nothing,
        destructive: false,
        open_world: false,
        coordinates: false,
        summary: "every verb grouped by the moment it is used, or one verb in full",
        subcommands: &[],
        kinds: &[],
        min_positionals: 0,
        max_positionals: 2,
        positional_help: "[<verb> [<kind>]]",
        flags: &[],
        refuses: &[
            refuses(ExitCode::NotFound, "no such verb; never a fallback to the general listing"),
            refuses(ExitCode::NotFound, "no such kind of that verb; never a fallback to the whole verb"),
            refuses(ExitCode::Generic, "a kind after a verb that writes no kinds"),
            UNPARSEABLE_CALL,
        ],
        notes: &["a second word names one kind of a verb that writes several, as in ank help new adr: what that kind takes, requires and refuses"],
        refuses_globals: &[],
        output: &[one(HELP_OUT)],
        owner_task: None,
    },
];

pub fn spec_of(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|c| c.name == name)
}

/// One kind of a verb, by the name a caller types after it.
pub fn kind_of(spec: &CommandSpec, name: &str) -> Option<&'static Kind> {
    spec.kinds.iter().find(|k| k.name == name)
}

pub fn known_flags(spec: &CommandSpec) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = spec.flags.iter().map(|f| f.name).collect();
    v.extend(GLOBAL_FLAGS.iter().map(|f| f.name));
    v.sort_unstable();
    v
}

pub fn find_flag(spec: &CommandSpec, name: &str) -> Option<FlagSpec> {
    spec.flags
        .iter()
        .chain(GLOBAL_FLAGS.iter())
        .find(|f| f.name == name)
        .copied()
}

/// The usage line of a verb, derived from the table and never written beside it.
///
/// Here rather than with the `help` rendering because it is not a rendering
/// choice: `ank claim <id>` is what the surface *is*, it appears in the listing,
/// in the per-verb page, in `--json` and in the hint of a parse error, and a
/// second way of spelling it would be a second surface.
pub fn usage(spec: &CommandSpec) -> String {
    let mut s = format!("ank {}", spec.name);
    if !spec.subcommands.is_empty() {
        s.push_str(&format!(" <{}>", spec.subcommands.join("|")));
    }
    if !spec.positional_help.is_empty() {
        s.push(' ');
        s.push_str(spec.positional_help);
    }
    s
}
