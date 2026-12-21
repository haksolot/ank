//! Conformance of the bootstrap skill.
//!
//! `skill/SKILL.md` is not documentation: it is loaded into an agent's context
//! permanently, on every session, in every repository that installs it. That is
//! what makes its content the thing actually frozen (ADR-cfc74e53a744) -- the
//! dispatch table refuses nobody, and the two modes exist because this file
//! teaches them and teaches nothing else. Four properties are therefore worth a
//! test rather than a habit: that it carries the whole loop, that it carries
//! the planning that fills the loop, that it stays small enough to be worth
//! loading, and that a copy in the wild says which revision it is.
//!
//! This file exists because the task's declared verifier is `cargo-test`. A
//! criterion nothing executes is a criterion nobody checked, and a proof that
//! covers less than it appears to is worse than a missing one.

use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

fn repo_file(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The contract's source, `skill/ank.md`: embedded, printed by `ank skills
/// ank`, and installed by no channel (ADR-cfc74e53a744). What it teaches is
/// held on what the binary prints, `printed_contract`; the file is read here
/// for what only the file has, its revision and its length.
fn skill() -> String {
    repo_file("skill/ank.md")
}

/// The one installed file, `skill/SKILL.md`: a stub that triggers and hands
/// over to `ank skills ank` (ADR-cfc74e53a744).
fn stub() -> String {
    repo_file("skill/SKILL.md")
}

// ---------------------------------------------------------------------------
// §4's order, and the listing that has to match it (TASK-973fc0173b98)
// ---------------------------------------------------------------------------

/// The leading verb of a usage line, `ank <verb> ...`.
///
/// `ank --version` yields nothing and is meant to: it is not a verb, and §4
/// says so in as many words.
fn leading_verb(line: &str) -> Option<String> {
    let rest = line.strip_prefix("ank ")?;
    let verb: String = rest.chars().take_while(char::is_ascii_lowercase).collect();
    (!verb.is_empty()).then_some(verb)
}

fn push_once(verbs: &mut Vec<String>, verb: String) {
    if !verbs.contains(&verb) {
        verbs.push(verb);
    }
}

/// The specification document carrying §4's `Commands` block.
///
/// **Read through the binary, and that is the point rather than a detour.** The
/// specification is no longer a file in `docs/` — it is ten entities of kind
/// `spec` in `.ank/` (ADR-c88f99e1c16e) — and `.ank/` is reached through the CLI
/// and never by opening the files (ADR-3c8d94a0bbe0). A test that walked the
/// directory would be the one reader in the repository exempt from the rule the
/// repository enforces on every agent.
///
/// The document is found by what it carries rather than by its id, so a
/// supersession that replaces it keeps this test green: an id pinned here would
/// have to be re-typed on every revision, and the revision that forgot would
/// look like a passing suite.
///
/// **Read once for the whole binary.** Three tests want this document and
/// `cargo test` runs them on three threads, so this used to put three
/// concurrent readers on one corpus — which is how TASK-e9dfaf187a1b was found:
/// green here, red on all three platforms in CI, the shape of a concurrency
/// defect rather than of a flake. That defect is fixed in the index itself and
/// has its own test, so this is now what it looks like: eleven process spawns
/// instead of thirty-three, for a document that does not change between three
/// reads of it.
fn section_4_document() -> String {
    static DOC: OnceLock<String> = OnceLock::new();
    DOC.get_or_init(read_section_4_document).clone()
}

/// **A proposed successor is not the specification yet, and this is where that
/// bites.** While a supersession is in flight two documents carry the block —
/// the ratified one and its replacement — and the suite has to read the one the
/// corpus is actually held to. `accept` is what makes a document binding, so
/// the ratified one wins, and after ratification the question does not arise
/// again: the predecessor is `superseded` and carries nothing anybody reads.
///
/// The fallback to *any* document that carries it is for the corpus that has
/// none accepted at all — a fresh split, a bootstrap — where reading the draft
/// is better than refusing to read.
fn read_section_4_document() -> String {
    let ids = ank(&["find", "--type", "spec", "--json"]);
    let mut carrying: Vec<String> = Vec::new();
    for id in ids
        .split("\"id\":\"")
        .skip(1)
        .filter_map(|s| s.split('"').next())
    {
        let body = ank(&["show", id]);
        if body.lines().any(|l| l.trim() == "### Commands") {
            carrying.push(body);
        }
    }
    // `superseded` is filtered out with `proposed` rather than kept beside
    // `accepted`: a replaced document is not what the corpus is held to either,
    // and letting one through would make the suite read the surface out of the
    // document that was just retired.
    let ratified: Vec<String> = carrying
        .iter()
        .filter(|body| body.lines().any(|l| l.trim_end() == "status: accepted"))
        .cloned()
        .collect();
    let mut candidates = if ratified.is_empty() {
        carrying
    } else {
        ratified
    };
    assert_eq!(
        candidates.len(),
        1,
        "exactly one ratified spec document must carry §4's Commands block, and \
         {} do: the block is what this suite reads the surface out of, so \
         neither zero nor two is a state it can guess its way through",
        candidates.len()
    );
    candidates.pop().expect("one document carries the block")
}

/// The binary, run from this crate's directory so that the walk of §6 resolves
/// the repository's own corpus.
fn ank(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_ank"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the binary must have been built");
    assert!(
        out.status.success(),
        "ank {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// The verbs of §4's `Commands` block, in the order the block lists them.
///
/// Read from the specification rather than restated here: a second
/// hand-maintained copy of the order is the very drift this is checking for.
fn section_4_order() -> Vec<String> {
    let spec = section_4_document();
    let mut verbs = Vec::new();
    let mut seen_heading = false;
    let mut inside = false;
    for line in spec.lines() {
        if line.trim() == "### Commands" {
            seen_heading = true;
            continue;
        }
        if !seen_heading {
            continue;
        }
        if line.trim_start().starts_with("```") {
            // The opening fence, then the closing one: the block is over.
            if inside {
                break;
            }
            inside = true;
            continue;
        }
        if inside {
            if let Some(v) = leading_verb(line) {
                push_once(&mut verbs, v);
            }
        }
    }
    assert!(
        !verbs.is_empty(),
        "the Commands block of §4 was not found: this test reads the \
         specification, so a renamed heading must fail loudly rather than pass \
         on an empty list"
    );
    verbs
}

/// The listing, as the headings `ank help` prints and the verbs under each of
/// them (ADR-cfc74e53a744).
///
/// Through the binary, because the ADR is a statement about what the process
/// prints, not about the table it is derived from. The listing is everything
/// above the trailer, which opens with `global:` at column 0: a blank line is a
/// boundary *between* groups now, so a parser that stopped at the first one
/// would read six verbs and call that the whole surface. A folded description is
/// indented, and so opens neither a verb nor a group.
fn help_groups() -> Vec<(String, Vec<String>)> {
    let out = Command::new(env!("CARGO_BIN_EXE_ank"))
        .arg("help")
        .output()
        .expect("the binary must have been built");
    assert!(out.status.success(), "ank help must succeed");
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines().take_while(|l| !l.starts_with("global:")) {
        if let Some(v) = leading_verb(line) {
            let group = groups
                .last_mut()
                .unwrap_or_else(|| panic!("a verb stands above every heading:\n{text}"));
            push_once(&mut group.1, v);
        } else if !line.trim().is_empty() && !line.starts_with(' ') {
            groups.push((line.to_string(), Vec::new()));
        }
    }
    assert!(!groups.is_empty(), "ank help printed no group");
    groups
}

/// The verbs `ank help` prints, in the order it prints them.
fn help_order() -> Vec<String> {
    let verbs: Vec<String> = help_groups()
        .into_iter()
        .flat_map(|(_, verbs)| verbs)
        .collect();
    assert!(!verbs.is_empty(), "ank help printed no verb");
    verbs
}

/// Verbs §4 specifies and the binary does not dispatch yet.
///
/// **The list is empty, and it stays.** `read` was declared here while its
/// ratification was in flight
/// (TASK-d055f8ab836b) and removed in the commit that shipped it
/// (TASK-e3370ef322d8), because `read_section_4_document` reads the ratified
/// document on purpose and a verb therefore cannot ship in the landing that
/// puts it in §4: between the two sits a signed `accept`, which is a human act.
///
/// `tui` went the same way. TASK-8108e3771ba0 put the line in the Commands
/// block of the §4 document of the day and declared the verb here, the
/// ratification of that revision was signed, and TASK-49746735127f dispatched
/// the verb and removed the declaration in the commit that did it -- which is
/// what the second test below forces: a declared verb that has started
/// shipping fails until the line is gone.
///
/// `mcp` and `watch` were both declared here (ADR-fd98f4bc6dea,
/// ADR-4b45f344344f, TASK-36666e36744e), while the §4 document of the day was
/// still `proposed` and the block this suite walks was its predecessor: the
/// signed `accept` is the moment §4 gains a verb, and declaring it beforehand
/// is what makes the ratification itself green rather than red on a human act
/// nobody is watching. Both have now been through the round trip whole -- the document is
/// ratified, TASK-e655d28c83cb dispatched `mcp` and TASK-9dd22f2b0430
/// dispatched `watch`, and each lost its entry here in the very commit that
/// started shipping it, because the test below fails a declared verb that has
/// started shipping. §4's Commands block and the binary's dispatch table now
/// name the same verbs, with nothing in between.
///
/// The list stays even when it is empty, because it is the only place a future
/// verb may be declared missing, and because the test below fails the moment a
/// declared one starts shipping -- so the declaration cannot outlive the gap it
/// describes.
///
/// `scope`, `graph`, `status`, `edit` and `tui` were all here in turn, which is
/// the guard working as intended rather than a maintenance chore: shipping each
/// of them (TASK-e717ee625c5c, TASK-253e897d3330, TASK-15336a0012d5,
/// TASK-7ed19b16895e, TASK-49746735127f) turned the suite red until this line
/// was edited, in the same commit.
///
/// `skills` was declared here ahead of the ratification of the §4 document
/// that lists it, now SPEC-49a0cb7a7bea, and left in the commit of
/// TASK-544ec9655570 that ships it.
///
/// `update` was declared here ahead of the ratification of the §4 document
/// that lists it (ADR-35a57bfe4cde), and left in the commit of
/// TASK-161c402c27fb that ships it.
///
/// `archive` was declared here ahead of the ratification of the §4 document
/// that lists it (ADR-467ce7e9cda1, TASK-2ffdb4cd7806), and left in the commit
/// of TASK-97fd1992567a that ships it.
///
/// `signers` was declared here because the §4 document that lists it, now
/// SPEC-49a0cb7a7bea, declared it ahead of its dispatch (ADR-5c6db7a161b8),
/// and it left in the commit of TASK-3a7a73ccf2b7 that ships it.
///
/// `hooks` was declared here ahead of the ratification of the §4 document that
/// lists it, SPEC-49a0cb7a7bea (ADR-67f7abf3657e, ADR-43cbb20dcbf1), and left
/// in the commit of TASK-f248037e8bab that ships it.
const NOT_YET_DISPATCHED: [&str; 0] = [];

/// A verb the binary no longer answers to and the ratified §4 still lists: it
/// left ahead of the document dropping it, because dropping it is a proposed
/// successor that only a signed `accept` makes binding.
///
/// `tui` left with the terminal reader (ADR-b472abab1abd, TASK-e2bc8b2b2c03).
/// SPEC-734add150ae2 drops its line and waits for ratification; until then
/// SPEC-49a0cb7a7bea is the document this suite reads, and it lists `tui`.
/// `a_retired_verb_is_still_listed_by_the_ratified_section_4` fails once the
/// ratified block stops listing it, which is the moment to remove the entry.
const RETIRED_FROM_SECTION_4: [&str; 1] = ["tui"];

/// A verb the binary answers to and §4 never mentions. `attest`, `init` and
/// `help` were exactly that until TASK-5c868c20472f, and a reader comparing the
/// two documents could not tell which one was wrong.
#[test]
fn every_dispatched_verb_is_listed_in_section_4() {
    let spec = section_4_order();
    for verb in help_order() {
        assert!(
            spec.contains(&verb),
            "`ank {verb}` is dispatched and §4's Commands block does not list \
             it: the specification is the source of truth (ADR-63b59c5c26f7), \
             so the block is what has to change"
        );
    }
}

/// The other direction, and the reason the exemption list stays honest. Every
/// verb §4 lists either ships or is declared unimplemented -- and a declared
/// one that has started shipping fails here until the declaration is removed.
#[test]
fn every_verb_section_4_lists_ships_or_is_declared_unimplemented() {
    let dispatched = help_order();
    for verb in section_4_order() {
        let ships = dispatched.contains(&verb);
        if RETIRED_FROM_SECTION_4.contains(&verb.as_str()) {
            assert!(
                !ships,
                "`ank {verb}` is declared retired and the binary dispatches it: \
                 remove it from RETIRED_FROM_SECTION_4 or from the binary"
            );
            continue;
        }
        let exempt = NOT_YET_DISPATCHED.contains(&verb.as_str());
        assert!(
            ships || exempt,
            "§4 lists `ank {verb}`, the binary does not dispatch it, and it is \
             not in NOT_YET_DISPATCHED: either implement it or declare it there \
             with its task"
        );
        assert!(
            !(ships && exempt),
            "`ank {verb}` ships and is still declared unimplemented: remove it \
             from NOT_YET_DISPATCHED, in the commit that implemented it"
        );
    }
}

/// The reverse guard of [`RETIRED_FROM_SECTION_4`]: an entry the ratified §4
/// no longer lists is an exemption exempting nothing, and it goes in the change
/// that follows the ratification.
#[test]
fn a_retired_verb_is_still_listed_by_the_ratified_section_4() {
    let spec = section_4_order();
    for verb in RETIRED_FROM_SECTION_4 {
        assert!(
            spec.iter().any(|v| v == verb),
            "§4 no longer lists `ank {verb}`: its successor is ratified, so \
             remove it from RETIRED_FROM_SECTION_4"
        );
    }
}

/// **Grouped by the moment a verb is used, and §4's order inside every group**
/// (ADR-cfc74e53a744). Until
/// this test the ADR described the output rather than constraining it, and the
/// two orders agreed only while somebody remembered. Fixing the drift of
/// TASK-5c868c20472f introduced a fresh one in the same edit -- `attest` placed
/// after `check` where the binary prints it before -- and only a diff caught it.
///
/// The assertion moved from the listing as a whole to each of its sections, and
/// that is the whole of what the grouping changed: it is a second axis laid over
/// §4's order, not a re-sort, so a verb still never moves relative to its
/// neighbours. Asserting the old global order would now be asserting the clause
/// that was superseded.
#[test]
fn help_prints_section_4s_order_inside_every_group() {
    let spec = section_4_order();
    let groups = help_groups();
    assert!(
        groups.len() > 1,
        "the listing prints one section, so nothing groups it"
    );
    for (heading, printed) in &groups {
        assert!(!printed.is_empty(), "'{heading}' has no verb under it");
        let expected: Vec<String> = spec
            .iter()
            .filter(|v| printed.contains(v))
            .cloned()
            .collect();
        assert_eq!(
            &expected, printed,
            "'{heading}' must print §4's order, minus what it does not hold"
        );
    }
}

/// The loop and what is off it: how work gets done (ADR-cfc74e53a744).
const LOOP_VERBS: [&str; 8] = [
    "context", "claim", "show", "log", "done", "new", "find", "release",
];

/// Planning: how the work that gets done comes to exist (ADR-cfc74e53a744).
///
/// `new adr` is spelled out rather than covered by `new`, because the whole
/// point of the addition is the path from noticing an architectural problem to
/// recording one — and `ank new task` alone does not carry it.
const PLANNING_VERBS: [&str; 5] = ["review", "graph", "check", "amend", "new adr"];

/// Investigation: how an agent arrives informed (ADR-cfc74e53a744).
///
/// The two that carry the mode are `scope` and `status`: they answer *what
/// governs this file* and *where am I*, they were shipped long before this, and
/// an agent taught only the loop had the question and not the verb. `find
/// --type spec` is the third, and it is what the corpus gained when the
/// specification became entities of it (ADR-c88f99e1c16e) — the normative
/// answer reachable from inside the tool.
///
/// `log` is deliberately absent from this list although the mode teaches its
/// read form: the string `ank log` is already required by the loop, so
/// asserting it here would assert nothing. What guards the read form is
/// `the_skill_teaches_the_read_form_of_log` below.
const INVESTIGATION_VERBS: [&str; 3] = ["scope", "status", "find --type spec"];

#[test]
fn the_skill_carries_the_whole_loop() {
    let text = printed_contract();
    for verb in LOOP_VERBS {
        assert!(
            text.contains(&format!("ank {verb}")),
            "SKILL.md never shows `ank {verb}`, and an agent only knows the \
             verbs this file names"
        );
    }
}

/// The half ADR-cfc74e53a744 added. An agent taught only the loop can execute
/// work and cannot propose a decision, correct a graph, or notice the corpus
/// has gone incoherent -- which is the gap that ADR names and this asserts is
/// closed.
///
/// **What this checks is that the verb is named, not that it is explained**,
/// exactly as `the_skill_carries_the_whole_loop` has always done: the summary
/// block at the top of the file satisfies it on its own. That is the right
/// standard here, because the property being protected is the one the ADR
/// states -- "a verb it does not name is a verb that does not come up" (§11) --
/// and it was measured: deleting the explanatory paragraph alone leaves this
/// green, deleting the name from both places turns it red.
#[test]
fn the_skill_carries_the_planning_mode() {
    let text = printed_contract();
    for verb in PLANNING_VERBS {
        assert!(
            text.contains(&format!("ank {verb}")),
            "SKILL.md never shows `ank {verb}`: planning is frozen content \
             now, not an optional extra"
        );
    }
}

/// The third mode ADR-cfc74e53a744 added, asserted on the same terms as the
/// other two: the verb is named, because an agent only knows the verbs this
/// file names.
#[test]
fn the_skill_carries_the_investigation_mode() {
    let text = printed_contract();
    for verb in INVESTIGATION_VERBS {
        assert!(
            text.contains(&format!("ank {verb}")),
            "SKILL.md never shows `ank {verb}`: an agent that cannot ask what \
             governs a file, or where it is, investigates by guessing"
        );
    }
}

/// **The read form of `log` is taught, and it is the half that is easy to lose**
/// (ADR-cfc74e53a744).
///
/// `ank log "<message>"` writes and renews the claim; `ank log <id>` reads, needs
/// no claim, and is where the previous holder said why they handed the task
/// back. The loop already forces the write form to appear, so a test on `ank
/// log` alone would pass on a file that teaches only writing — which is exactly
/// the state this mode was added to end.
#[test]
fn the_skill_teaches_the_read_form_of_log() {
    let text = printed_contract();
    assert!(
        text.contains("ank log <id>"),
        "SKILL.md shows `ank log` only as a write: the read form is how a \
         holder inherits what the last one learned, and an agent that has not \
         been told about it repeats them"
    );
}

/// **The file says why before it says how** (ADR-cfc74e53a744).
///
/// Asserted by the two things the argument has to establish rather than by any
/// phrasing, on the standard the accept and styling tests already set: a test
/// pinned to one sentence fails on a correct rewrite and reports it as a
/// removal. An agent that knows the moves and not what they protect is the one
/// that works around them in good faith.
#[test]
fn the_skill_says_what_the_rules_protect() {
    let text = printed_contract();
    for token in ["two planes", "anchored"] {
        assert!(
            text.contains(token),
            "SKILL.md does not say {token:?}: it teaches the verbs without the \
             model behind them, which is the gap ADR-cfc74e53a744 closed"
        );
    }
}

/// **`accept` is described and never invited** (ADR-cfc74e53a744).
///
/// The two halves are one rule and neither works alone. The skill must say what
/// `accept` is, so a planning agent knows where its own authority ends rather
/// than discovering the boundary by hitting it; and it must never show the
/// command form, because showing a command is how a file that is loaded
/// permanently invites it to be run.
/// The description is asserted by the three things it has to say rather than by
/// one exact phrase: a test pinned to `` `accept` `` with its backticks fails
/// on a rewording that is perfectly correct, and a test that cannot tell a
/// rewrite from a removal is a test nobody trusts twice.
#[test]
fn the_skill_describes_accept_without_inviting_it() {
    let text = printed_contract();
    for token in ["accept", "signed", "default branch"] {
        assert!(
            text.contains(token),
            "SKILL.md does not say {token:?} about `accept`: an agent that \
             cannot see the one hard authority line will find it by hitting it"
        );
    }
    // The other half is `the_skill_teaches_nothing_beyond_what_is_frozen`,
    // which keeps `ank accept` out. Described, never invited -- and neither
    // assertion means anything without the other.
}

/// The budget is the reason: §9 puts the loop, the planning that fills it and
/// the mental model behind both here, and sends flag detail to `ank help`,
/// loaded on demand. The number is a ceiling to notice drift, not a target to
/// fill.
///
/// It moved twice, from 80/700 to 140/1200 and then to 180/1500, and each time
/// because a decision said so — which is the only way it is allowed to move.
/// A ceiling raised to accommodate whatever was just written is not a ceiling.
/// The number in force is the one ADR-cfc74e53a744 states; which decision made
/// which move is the corpus's to answer, and `ank show` walks `supersedes:`.
///
/// The last move carries a measurement the earlier ones did not: what a session
/// pays for unconditionally is the frontmatter, `~58 tok` of `name` and
/// `description`, and the body is read when the skill is invoked. The ceiling
/// is kept for the by-hand route, which copies the whole file into whatever a
/// harness loads — it bounds the worst route rather than the measured one.
#[test]
fn the_skill_stays_within_one_page() {
    let text = skill();
    let lines = text.lines().count();
    let words = text.split_whitespace().count();
    assert!(
        lines <= 180,
        "SKILL.md is {lines} lines: a harness that loads the whole file pays \
         for every one of them, every session. Move detail to `ank help`."
    );
    assert!(words <= 1500, "SKILL.md is {words} words, over the ceiling");
}

/// These verbs run for whoever types them -- nothing here is refused to an
/// agent (ADR-cfc74e53a744). What this asserts is narrower and is the whole of
/// the freeze: SKILL.md does not *teach* them. Naming one as a thing to run
/// would grow what every session pays for, by habit rather than by decision,
/// which is how a permanently loaded file actually grows.
///
/// The list shrinks only by decision, and it has three times. `show` left it
/// when it moved into the loop, back when the loop was still called a surface;
/// `review`, `check` and `amend` left it when planning was bought with a raised
/// ceiling, which said so; `status` and `scope` left it when investigation was
/// bought the same way. The decision in force is ADR-cfc74e53a744, and which
/// earlier one made which removal is what `supersedes:` carries. `accept` is
/// the interesting survivor: the skill now *describes* it, and still must not
/// show the command, so it stays here while
/// `the_skill_describes_accept_without_inviting_it` holds the other half.
///
/// What is left is `close`, `attest` and `edit`, and they are left for the
/// ordinary reason rather than by oversight: nothing has decided they are worth
/// what every session pays for them. Each one costs a succession.
#[test]
fn the_skill_teaches_nothing_beyond_what_is_frozen() {
    let text = printed_contract();
    // `reject` is `accept`'s other half and a human act on its terms
    // (ADR-0f4248812651), so it is shown no more than `accept` is.
    for verb in ["accept", "reject", "close", "attest", "edit"] {
        assert!(
            !text.contains(&format!("ank {verb}")),
            "SKILL.md shows `ank {verb}`, which is outside the content it is \
             frozen at"
        );
    }
}

/// **What an agent reads is plain bytes, and the skill says so**
/// (TASK-21031b516bb2).
///
/// The guarantee existed and was written down everywhere except the one file
/// every agent actually loads. That gap has a cost the others do not: an agent
/// that does not know the rule can reasonably suspect its input of carrying
/// escape sequences, and the repairs it would then reach for -- stripping
/// output, hunting for a `--no-color` that does not exist, preferring `--json`
/// for cleanliness rather than for parsing -- are all wasted work built on a
/// guess. Saying it once costs one line of a permanently loaded file and
/// removes the whole class.
///
/// Asserted by what the sentence has to establish rather than by its exact
/// wording, for the reason `the_skill_describes_accept_without_inviting_it`
/// records: a test pinned to one phrasing fails on a correct rewrite, and
/// reports it as a removal.
#[test]
fn the_skill_states_that_what_an_agent_reads_is_never_styled() {
    let text = printed_contract();
    for token in ["terminal", "pipe", "--json"] {
        assert!(
            text.contains(token),
            "SKILL.md does not say {token:?}: an agent that cannot read the \
             guarantee has to guess whether its input is styled, and every \
             repair it reaches for from that guess is wasted"
        );
    }
}

/// **The skill states the execution model the loop it teaches assumes**
/// (TASK-e3f4b6295b23).
///
/// §7 states it, `docs/getting-started.md` repeats it, and the one file every
/// agent actually loads said none of it: never a working tree of its own, never
/// a branch of its own, never `ANK_AGENT`. That gap costs more than a
/// documentation gap normally would, because the coordination the skill *does*
/// teach is only correct under the model. "It refuses when the task is held" is
/// true between agents with distinct identities; two sessions sharing the
/// fallback identity are one agent to the refs, and what they get instead is a
/// shared claim and a refusal handed to whichever of them asks second
/// (TASK-a548c95261a5).
///
/// Not a superseding ADR, and the reason is measured rather than assumed. What
/// ADR-cfc74e53a744 freezes is which *verbs* the file teaches, which
/// `the_skill_teaches_nothing_beyond_what_is_frozen` enforces, plus the ceiling
/// below. This adds neither a verb nor a flag: it is a fact about the
/// arrangement an agent is already working inside, the same register as "the
/// criterion is frozen at claim". TASK-21031b516bb2 added the styling guarantee
/// on exactly those terms — ceiling held, revision regenerated, a test to keep
/// it — and that is the recipe followed here.
///
/// Asserted by the three things the sentence has to establish, and by tokens no
/// other line of the file supplies, so that a correct rewrite passes and a
/// removal fails. `branch` would have been the natural fourth and is deliberately
/// not used: the file already says "finished on another branch", so a test
/// resting on it would stay green over a deleted paragraph.
#[test]
fn the_skill_states_the_execution_model_it_assumes() {
    let text = printed_contract();
    for token in ["worktree", "ANK_AGENT", "degraded"] {
        assert!(
            text.contains(token),
            "SKILL.md does not say {token:?}: an agent that has loaded only this \
             file knows the loop and not the arrangement the loop assumes, and \
             the coordination it teaches is only correct under that arrangement"
        );
    }
}

/// **The skill says how to choose work when other agents are running**
/// (TASK-182a7f58cdd6).
///
/// The file already stated the arrangement — a tree per agent, an identity per
/// session — which is how *not* to become the second agent in one perimeter. It
/// said nothing about being one legitimately, and two ratified decisions
/// produce exactly the output that case needs: ADR-052accd6e3b2 names a live
/// claim whose scope intersects yours at claim time and takes the task anyway,
/// and ADR-47e2ac102f58 makes `status` report this checkout's drift from the
/// default branch. Both are answers to a question the skill never told anyone
/// to ask, so the answers reached no reader.
///
/// The failures that costs are silent when made and expensive when they
/// surface: a task picked off the top of a list overlaps work already running
/// and is found at review, and a branch cut from a stale base is green here and
/// red on the machine that merges.
///
/// Not a superseding ADR, on the same measurement as the test above. What is
/// frozen is which *verbs* the file teaches plus the ceiling, and this adds
/// neither a verb nor a flag: `status`, `claim` and `graph` are all taught
/// already, and what is new is which question to put to them. The ceiling held
/// at 173 lines and 1489 words of 180 and 1500 — written to fit rather than
/// measured and then excused.
///
/// Asserted on tokens no other line of the file supplies, so a rewrite that
/// keeps the teaching passes and a deletion fails. `graph` and `status` would
/// each have been the natural choice and are deliberately not used: the file
/// names both verbs elsewhere, so a test resting on them would stay green over
/// a deleted paragraph.
#[test]
fn the_skill_says_how_to_choose_work_beside_another_agent() {
    let text = printed_contract();
    for token in ["intersects", "unblocked", "collide"] {
        assert!(
            text.contains(token),
            "SKILL.md does not say {token:?}: an agent that has loaded only this \
             file knows it should have a tree of its own, and not how to pick a \
             task when somebody else already holds one — nor that taking none \
             is an available answer"
        );
    }
}

// ---------------------------------------------------------------------------
// Which revision is installed (TASK-b495234f192c)
// ---------------------------------------------------------------------------

/// Frontmatter and body, split on the same delimiters the entity format uses.
/// A second rule for a second file is a second thing to get wrong.
///
/// Line endings are unified first: `.gitattributes` covers `.ank/**` and not
/// `skill/`, so a Windows checkout of this file can legitimately be CRLF and
/// the closing delimiter is then `\r\n---\r\n`.
fn split_skill(text: &str) -> (String, String) {
    let lf = text.replace("\r\n", "\n");
    let rest = lf
        .strip_prefix("---\n")
        .expect("SKILL.md must open with frontmatter")
        .to_string();
    let end = rest
        .find("\n---\n")
        .expect("SKILL.md frontmatter must be closed");
    (
        rest[..end].to_string(),
        rest[end + "\n---\n".len()..].to_string(),
    )
}

/// The value the frontmatter declares under `metadata.revision`, unquoted.
fn declared_revision(front: &str) -> Option<String> {
    front.lines().find_map(|l| {
        let v = l.trim().strip_prefix("revision:")?;
        Some(v.trim().trim_matches('"').to_string())
    })
}

/// **A copy in the wild says which revision it is.** Measured on 2026-08-02:
/// the SKILL.md installed at `~/.claude/skills/ank` was byte-identical to the
/// blob at a004ac7, two commits and nine hours behind a tree that had just
/// withdrawn the invitation to read `.ank/` by hand -- the rule
/// ADR-3c8d94a0bbe0 states today. It was not merely old, it instructed against
/// a ratified decision -- and it carried nothing by which its reader or its
/// owner could have noticed.
///
/// The marker is a hash of the body rather than a version anyone keeps by hand,
/// for two reasons. A hand-kept number drifts the first time somebody edits the
/// body and forgets it, whereas this one cannot: the assertion below recomputes
/// it. And a date would not have caught the case above -- a004ac7 at 10:18 and
/// 7429cdd at 19:16 shipped on the same day, so a date-stamped stale copy would
/// have looked current.
///
/// It sits in `metadata`, which the Agent Skills standard defines as an
/// arbitrary map for properties the standard does not itself define, so it is
/// metadata about the file and not part of what the file teaches. That is the
/// whole of the freeze (ADR-cfc74e53a744), and the three assertions above are
/// the enforcement -- none of them moves because of a fingerprint.
#[test]
fn the_skill_says_which_revision_it_is() {
    let text = skill();
    let (front, body) = split_skill(&text);

    let declared = declared_revision(&front).unwrap_or_else(|| {
        panic!(
            "SKILL.md declares no metadata.revision, so an installed copy \
             identifies itself to nobody"
        )
    });
    let actual = ank_core::freeze_hash_short(&body);

    assert_eq!(
        declared, actual,
        "SKILL.md was edited without its revision: set metadata.revision to \
         \"{actual}\""
    );
}

// ---------------------------------------------------------------------------
// The siblings, anchored the same way (ADR-cfc74e53a744, TASK-e26516d35da9)
// ---------------------------------------------------------------------------

/// The methods beside the contract: every `skill/<name>.md` but the contract
/// and the stub, as `(name, content)`. Discovered rather than listed, so a
/// method added later is anchored by the tests below without anyone
/// remembering to enrol it.
fn sibling_skills() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skill");
    let mut found = Vec::new();
    for entry in fs::read_dir(&root).expect("skill/ must exist") {
        let path = entry.expect("skill/ must be readable").path();
        let Some(name) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".md"))
        else {
            continue;
        };
        if !path.is_file() || name == "SKILL" || name == "ank" {
            continue;
        }
        found.push((
            name.to_string(),
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        ));
    }
    found.sort();
    found
}

/// The six methods ADR-cfc74e53a744 names, all of them in the tree now that
/// `tdd` has landed with TASK-135cde611e3f, `diagnose` with TASK-587a185bef49
/// and `herdr` with ADR-2fc9b88cc0bd. A sibling
/// beyond these is allowed and anchored like the rest; one of these missing is
/// the skill system shipping a contract without its policies -- the tests below
/// hold whatever exists, and this one is what makes a sibling's disappearance a
/// failure rather than a silence.
#[test]
fn the_named_sibling_skills_exist() {
    let names: Vec<String> = sibling_skills().into_iter().map(|(n, _)| n).collect();
    for expected in ["diagnose", "drift", "herdr", "loop", "plan", "tdd"] {
        assert!(
            names.contains(&expected.to_string()),
            "skill/{expected}.md is missing: ADR-cfc74e53a744 names \
             it as one of the methods beside the contract"
        );
    }
}

/// The `## The skills` section of the contract, up to the next heading.
fn skills_section(text: &str) -> &str {
    let start = text
        .find("## The skills")
        .expect("SKILL.md has a The skills section");
    let rest = &text[start + "## The skills".len()..];
    &rest[..rest.find("\n## ").unwrap_or(rest.len())]
}

/// **The contract names every sibling.** Every agent loads the contract, and a
/// sibling it does not name is found only through its description -- the gap
/// TASK-a93242aa89aa closed for `ank-herdr`. Discovered from the tree, so a
/// seventh directory fails here until the contract names it, rather than
/// being noticed by a reader.
#[test]
fn the_contract_names_every_sibling_skill() {
    let text = skill();
    let section = skills_section(&text);
    for (name, _) in sibling_skills() {
        let entry = format!("ank-{name}");
        assert!(
            section
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .any(|word| word == entry),
            "skill/{name}.md exists, but the skills section of \
             skill/SKILL.md does not name {entry}: list it beside the other \
             siblings, one line saying what activity it carries"
        );
    }
    assert!(
        section.lines().any(|line| line.contains("ank-herdr")
            && line.contains("several agents")
            && line.contains("herdr-core terminal")),
        "the skills section must say, on the ank-herdr line, that it \
         orchestrates several agents from a herdr-core terminal"
    );
}

/// The body of `skill/herdr.md`, frontmatter set aside.
fn herdr_skill() -> (String, String) {
    let text = repo_file("skill/herdr.md");
    split_skill(&text)
}

/// The one line of `body` carrying every token, or a failure naming the point
/// the skill no longer teaches. A point is held to a line, not to the file:
/// tokens scattered across paragraphs would pass on a body that teaches none
/// of them.
fn line_teaching<'a>(body: &'a str, point: &str, tokens: &[&str]) -> &'a str {
    body.lines()
        .find(|line| tokens.iter().all(|t| line.contains(t)))
        .unwrap_or_else(|| {
            panic!(
                "skill/herdr.md has no line teaching that {point}: no line \
                 carries all of {tokens:?}"
            )
        })
}

/// **The sibling announces itself where it applies and nowhere else.** The
/// description is the part every session pays for (ADR-cfc74e53a744), so it
/// names the one place the policy is for, a herdr-core terminal, and stays
/// short.
#[test]
fn the_herdr_sibling_is_named_and_triggers_in_a_herdr_core_terminal() {
    let (front, _) = herdr_skill();
    assert!(
        front.lines().any(|l| l.trim() == "name: ank-herdr"),
        "skill/herdr.md is not named ank-herdr:\n{front}"
    );
    let description = front
        .lines()
        .find_map(|l| l.strip_prefix("description:"))
        .map(str::trim)
        .expect("skill/herdr.md declares a description");
    assert!(
        description.chars().count() < 300,
        "the description is {} characters, and every session pays for it: {description}",
        description.chars().count()
    );
    assert!(
        description.contains("herdr-core terminal"),
        "the description does not name the herdr-core terminal as its trigger: {description}"
    );
}

/// **Each point ADR-2fc9b88cc0bd and TASK-b096b2c9d6d3 name is taught on a
/// line of its own.** These are what running ank agents through herdr has
/// measured, and the reason the sibling exists: each one, missed, cost a run.
#[test]
fn the_herdr_sibling_teaches_the_ank_layer_of_a_run() {
    let (_, body) = herdr_skill();
    line_teaching(
        &body,
        "it stops outside a herdr-core terminal",
        &["HC_TERMINAL_ID", "unset", "stop"],
    );
    line_teaching(
        &body,
        "herdr-core's syntax comes from herdr-core's own manual",
        &["hc --skill", "syntax"],
    );
    line_teaching(
        &body,
        "the orchestrator claims nothing and records no load",
        &["claims nothing", "no load"],
    );
    line_teaching(
        &body,
        "only ready tasks with disjoint scopes run together",
        &["ready", "disjoint"],
    );
    line_teaching(
        &body,
        "readiness and collisions are read from context, graph and status",
        &["ank context", "ank graph", "ank status"],
    );
    line_teaching(&body, "colliding pairs are named", &["colliding pair"]);
    line_teaching(
        &body,
        "each worker gets its own worktree, branch and identity",
        &["worktree", "branch", "ANK_AGENT", "per worker"],
    );
    line_teaching(
        &body,
        "ANK_AGENT, TMPDIR and PATH are set in the command that starts the worker",
        &["ANK_AGENT", "TMPDIR", "PATH", "command that starts"],
    );
    line_teaching(
        &body,
        "a worker inherits the herdr-core server's environment, not the orchestrator's",
        &["inherits", "herdr-core server", "environment"],
    );
    line_teaching(
        &body,
        "workers are launched at guard.edit claim, so an edit outside the claim is refused",
        &["ANK_GUARD_EDIT=claim", "worker", "refused"],
    );
    line_teaching(
        &body,
        "a worker told to wait stops, and needs a new prompt",
        &["wait", "stops", "prompt"],
    );
    line_teaching(
        &body,
        "branches land one at a time",
        &["land", "one at a time"],
    );
    line_teaching(
        &body,
        "a worker's worktree is removed once its branch has landed",
        &["remove", "worktree", "landed"],
    );
    line_teaching(
        &body,
        "accept waits for a human and is never part of a run",
        &["accept", "human"],
    );
}

/// Every file `git` knows in the tree, tracked or not yet added, ignored files
/// aside, as paths relative to the repository root.
fn tree_files() -> Vec<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])
        .current_dir(&root)
        .output()
        .expect("git ls-files runs in the repository");
    assert!(out.status.success(), "git ls-files failed");
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| root.join(p).is_file())
        .map(str::to_string)
        .collect()
}

fn tree_bytes(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel);
    String::from_utf8_lossy(&fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .into_owned()
}

/// **The retired runtime is named nowhere an agent or a reader looks.**
/// ADR-2fc9b88cc0bd moved orchestration to herdr-core: its terminals export no
/// herdr environment flag, have no panes, and take their syntax from `hc`. The
/// phrases are assembled here so that this file does not name them itself.
#[test]
fn no_page_or_test_names_the_retired_herdr_runtime() {
    let retired = [
        concat!("HERDR", "_ENV"),
        concat!("herdr ", "--skill"),
        concat!("herdr ", "pane"),
    ];
    let mut found = Vec::new();
    for rel in tree_files() {
        let covered = ["skill/", "docs/", "crates/ank-cli/tests/"]
            .iter()
            .any(|d| rel.starts_with(d))
            || rel == "CLAUDE.md";
        if !covered {
            continue;
        }
        let text = tree_bytes(&rel);
        for phrase in retired {
            if text.contains(phrase) {
                found.push(format!("{rel}: {phrase}"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the retired herdr runtime is still named; ADR-2fc9b88cc0bd teaches \
         herdr-core through hc:\n{}",
        found.join("\n")
    );
}

/// **A superseded decision is cited by its successor.** ADR-2fc9b88cc0bd
/// supersedes the ADR that first made orchestration a sibling; no file outside
/// `.ank/` names the retired id, in its long form or its short one, and the
/// places that cited it name the successor.
#[test]
fn no_file_outside_the_corpus_cites_the_superseded_orchestration_adr() {
    let long = concat!("ADR-", "55449b7f4f8f");
    let short = concat!("ADR-", "5544");
    let mut found = Vec::new();
    for rel in tree_files() {
        if rel.starts_with(".ank/") {
            continue;
        }
        let text = tree_bytes(&rel);
        if text.contains(long) || text.contains(short) {
            found.push(rel);
        }
    }
    assert!(
        found.is_empty(),
        "these files cite {long} or {short}, which ADR-2fc9b88cc0bd supersedes: \
         name the successor instead:\n{}",
        found.join("\n")
    );
    assert!(
        repo_file("docs/multi-agent.md").contains("ADR-2fc9b88cc0bd"),
        "docs/multi-agent.md no longer names ADR-2fc9b88cc0bd, the decision \
         its orchestration section rests on"
    );
}

/// **Every file under `skill/` declares a revision that is the hash of its
/// body** (ADR-cfc74e53a744): the stub, the contract and each method, walked
/// rather than listed, because TASK-b495234f192c measured what an unanchored
/// copy costs and the failure does not care which file it happens to.
#[test]
fn every_file_under_skill_says_which_revision_it_is() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skill");
    let mut stack = vec![root.clone()];
    let mut seen = 0;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("skill/ must be readable") {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let rel = path.strip_prefix(&root).unwrap().display().to_string();
            let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("skill/{rel}: {e}"));
            let (front, body) = split_skill(&text);
            let declared = declared_revision(&front)
                .unwrap_or_else(|| panic!("skill/{rel} declares no metadata.revision"));
            let actual = ank_core::freeze_hash_short(&body);
            assert_eq!(
                declared, actual,
                "skill/{rel} was edited without its revision: set \
                 metadata.revision to \"{actual}\""
            );
            seen += 1;
        }
    }
    assert_eq!(seen, 8, "the stub, the contract and six methods");
}

/// The ceiling of ADR-cfc74e53a744 is per skill, for the by-hand route where a
/// harness loads whole files.
#[test]
fn every_sibling_skill_stays_within_one_page() {
    for (name, text) in sibling_skills() {
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        assert!(
            lines <= 180,
            "skill/{name}.md is {lines} lines, over the 180 ceiling"
        );
        assert!(
            words <= 1500,
            "skill/{name}.md is {words} words, over the 1500 ceiling"
        );
    }
}

/// A sibling states the contract applies and adds its own policy; it never
/// restates the rules, and it never shows the one command that is not an
/// agent's to run. Two files teaching one rule drift, and the drift between an
/// installed skill and a ratified decision is the measured failure this whole
/// suite exists around.
#[test]
fn every_sibling_defers_to_the_contract_and_never_invites_accept() {
    for (name, text) in sibling_skills() {
        assert!(
            text.contains("contract"),
            "skill/{name}.md never says the contract applies: a policy \
             that restates the rules is a second copy waiting to drift"
        );
        assert!(
            !text.contains("ank accept"),
            "skill/{name}.md shows `ank accept`: described, never invited \
             holds in every skill that mentions it (ADR-cfc74e53a744)"
        );
    }
}

/// **The plugin installs the stub alone** (ADR-cfc74e53a744): the manifest
/// lists `./skill` and no other directory, so no harness loads a copy of the
/// contract or of a method that a release could leave stale.
#[test]
fn the_plugin_manifest_lists_the_stub_directory_alone() {
    let manifest = repo_file(".claude-plugin/plugin.json");
    let list = manifest
        .split_once("\"skills\"")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list.to_string())
        .expect(".claude-plugin/plugin.json lists no skills");
    let dirs: Vec<&str> = list.split('"').filter(|s| s.starts_with("./")).collect();
    assert_eq!(dirs, ["./skill"], "{manifest}");
}

/// **No file but the stub is named `SKILL.md`.** A channel that discovers
/// skills by that name, the skills CLI walking a repository among them, finds
/// the stub and nothing else, so the contract and the methods are embedded and
/// never installed.
#[test]
fn no_file_under_skill_but_the_stub_is_named_skill_md() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skill");
    let mut stack = vec![root.clone()];
    let mut named = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some("SKILL.md") {
                named.push(path.strip_prefix(&root).unwrap().display().to_string());
            }
        }
    }
    assert_eq!(named, ["SKILL.md"]);
}

// ---------------------------------------------------------------------------
// The stub, and the contract the binary prints (ADR-cfc74e53a744)
// ---------------------------------------------------------------------------

/// **The stub triggers and hands over, and teaches nothing a release changes.**
/// Under 40 lines; it names `ank skills ank`; it holds no verb table, no exit
/// code table and no rule; and its description still fires in a repository
/// holding `.ank/`.
#[test]
fn the_stub_names_the_contract_command_and_carries_no_verb_code_or_rule() {
    let text = stub();
    let lines = text.lines().count();
    assert!(
        lines < 40,
        "skill/SKILL.md is {lines} lines, a stub is under 40"
    );
    let (front, body) = split_skill(&text);
    assert!(front.lines().any(|l| l.trim() == "name: ank"), "{front}");
    let description = front
        .lines()
        .find_map(|l| l.strip_prefix("description:"))
        .expect("the stub declares a description");
    assert!(description.contains(".ank/"), "{description}");
    assert!(body.contains("ank skills ank"), "{body}");
    // No verb table: no usage line of a verb, indented or fenced.
    for line in body.lines() {
        let t = line.trim_start();
        assert!(
            !(line.starts_with(' ') && t.starts_with("ank ")) && !t.starts_with("```"),
            "skill/SKILL.md carries a verb table line: {line}"
        );
        // No exit code table: no line opening on a code and two spaces.
        let code =
            t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.get(1..3) == Some("  ");
        assert!(!code, "skill/SKILL.md carries an exit code line: {line}");
    }
    for rule in [
        "Rules that are not negotiable",
        "frozen at claim",
        "is binding",
        "opaque",
        "one working tree",
        "collide",
        "never styled",
    ] {
        assert!(
            !body.contains(rule),
            "skill/SKILL.md carries a rule: {rule:?}"
        );
    }
}

/// **What the contract carried on 1dbd58ff, the binary prints**
/// (ADR-cfc74e53a744): the model's three statements, the six rules and the
/// nine exit codes, as literals written from that revision, on the text
/// `ank skills ank` prints with its lines rejoined.
#[test]
fn the_printed_contract_carries_the_model_every_rule_and_the_exit_codes() {
    let flat = printed_contract()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for line in [
        "**Constraints and work are two planes, joined only by scope.**",
        "**Nothing is trusted, everything is anchored.**",
        "**So the tool is not a gatekeeper and never pretends to be one.**",
        "## Rules that are not negotiable",
        "- **The criterion is frozen at claim.**",
        "- **`constraint` in an ADR is binding**, not advice.",
        "- **`.ank/` is opaque, like `.git/`.**",
        "- **One agent, one working tree, one identity.**",
        "- **Take the task that cannot collide, or take none.**",
        "- **What you read is never styled.**",
        "Exit codes carry meaning, and errors always name the exact next command:",
        "1 generic",
        "2 no such entity, or a prefix matching several",
        "3 the entity moved under you: redo `context`",
        "4 not yours to take: held by another agent, or finished elsewhere",
        "5 a proof missing, malformed or refused, or a declared verifier that failed",
        "6 the state forbids the act: a frozen field diverged, or no claim is held",
        "7 a prerequisite is missing: blocked, no criterion, a mandatory flag absent, or you already hold a live claim",
        "8 `check` or `review` found a fault; a signal alone exits `0`",
        "9 an environment to repair rather than work that failed",
    ] {
        assert!(flat.contains(line), "ank skills ank no longer prints {line:?}");
    }
}

// ---------------------------------------------------------------------------
// No load record, and the method set (ADR-cfc74e53a744, ADR-a8f9c603a0e7)
// ---------------------------------------------------------------------------

/// **No method asks for a load record** (ADR-cfc74e53a744). `claim` prints the
/// method's text at the moment it applies, so an entry saying it was loaded
/// would record what the binary already did. `log --method` stays for the
/// entries already written and the stale installed copies that still call it,
/// and no file under `skill/` asks for it. ank-plan is the one file naming the
/// flag at all, because it is where a task is given its method.
#[test]
fn no_file_under_skill_asks_for_a_load_record_and_plan_sets_the_method() {
    let mut files = vec![("SKILL.md".to_string(), skill())];
    files.extend(
        sibling_skills()
            .into_iter()
            .map(|(n, t)| (format!("{n}/SKILL.md"), t)),
    );
    for (file, text) in &files {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            !flat.contains("log --method"),
            "skill/{file} asks for a load record, which ADR-cfc74e53a744 retired"
        );
        if file != "plan/SKILL.md" {
            assert!(
                !text.contains("--method"),
                "skill/{file} mentions --method, which only ank-plan carries"
            );
        }
    }

    let plan = repo_file("skill/plan.md");
    assert!(
        plan.contains("ank new task --method"),
        "skill/plan.md does not teach --method on ank new task, so no \
         planned task designates the policy its shape calls for"
    );
}

/// **The contract says a method exists, in one sentence and without the
/// flag.** Every agent loads it, so it is where an executor learns that the
/// task it claimed may name the sibling to load and that `ank context` is where
/// to read it. The flag stays out: setting it is ank-plan's, recording it the
/// executing siblings'.
#[test]
fn the_skill_says_a_claimed_task_may_name_its_method() {
    let text = skill();
    let flat = skills_section(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let sentences: Vec<&str> = flat.split(". ").filter(|s| s.contains("method")).collect();
    assert_eq!(
        sentences.len(),
        1,
        "The skills section of SKILL.md must name the method in exactly one \
         sentence, found {sentences:?}"
    );
    assert!(
        sentences[0].contains("claim") && sentences[0].contains("ank context"),
        "the sentence must say a claimed task may name its method and that \
         `ank context` prints it: {:?}",
        sentences[0]
    );
}

// ---------------------------------------------------------------------------
// Whether the two halves agree (TASK-ecda4070354f)
// ---------------------------------------------------------------------------

/// The `skill <rev>` token of `ank --version`, or `None` if the line does not
/// carry one.
fn printed_skill_revision() -> Option<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_ank"))
        .arg("--version")
        .output()
        .expect("the binary must have been built");
    assert!(out.status.success(), "ank --version must succeed");
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (_, after) = said.split_once("skill ")?;
    Some(
        after
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect(),
    )
}

/// **The binary and the skill can be compared with nothing else in hand.**
///
/// The two markers existed and said nothing about each other: TASK-548c518cb705
/// made the binary name its commit, TASK-b495234f192c made the skill name its
/// revision, and telling a stale installed skill from a current one still needed
/// a third value from somewhere — the repository, a release note, a person who
/// remembers.
///
/// What closes it is that the printed value is *derived* at build time from
/// `skill/SKILL.md` rather than typed. A stamp somebody maintains by hand would
/// reproduce the original failure one edit later, and would reproduce it
/// confidently.
///
/// Through the binary, because the claim is about what an agent holding only
/// that binary can read — a unit test on the formatting would pass on a build
/// whose stamp was never taken.
#[test]
fn the_binary_names_the_skill_revision_it_was_built_alongside() {
    let (front, body) = split_skill(&stub());
    let declared = declared_revision(&front).expect("SKILL.md declares no metadata.revision");

    let printed = printed_skill_revision().unwrap_or_else(|| {
        panic!(
            "`ank --version` names no skill revision, so a reader holding the \
             binary and the skill cannot tell whether the two agree"
        )
    });

    assert_ne!(
        printed, "unknown",
        "the build found no skill/SKILL.md to hash: this suite runs from the \
         repository, where it is there to be read"
    );
    assert_eq!(
        printed,
        ank_core::freeze_hash_short(&body),
        "the binary was built alongside a different SKILL.md than the one in \
         this tree: rebuild, and if it persists the stamp is not being derived \
         from the file"
    );
    assert_eq!(
        printed, declared,
        "the binary and the file disagree on the revision: whichever is stale, \
         the comparison this exists for would mislead its reader"
    );
}

// ---------------------------------------------------------------------------
// The skills the binary carries (ADR-e1d750884b82, TASK-544ec9655570)
// ---------------------------------------------------------------------------

/// Every skill in the tree as `(frontmatter name, path relative to the
/// repository, bytes)`, walked from the plugin manifest: the manifest is how a
/// harness finds the skills, and `the_plugin_manifest_lists_every_skill_directory`
/// above already holds it to the directories that exist.
fn manifest_skills() -> Vec<(String, String, Vec<u8>)> {
    let manifest = repo_file(".claude-plugin/plugin.json");
    let list = manifest
        .split_once("\"skills\"")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(list, _)| list.to_string())
        .expect(".claude-plugin/plugin.json lists no skills");
    let mut found: Vec<(String, String, Vec<u8>)> = list
        .split('"')
        .filter(|s| s.starts_with("./"))
        .map(|dir| {
            let rel = format!("{}/SKILL.md", dir.trim_start_matches("./"));
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(&rel);
            let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let (front, _) = split_skill(&String::from_utf8_lossy(&bytes));
            let name = front
                .lines()
                .find_map(|l| l.strip_prefix("name:"))
                .map(|v| v.trim().to_string())
                .unwrap_or_else(|| panic!("{rel} declares no name"));
            (name, rel, bytes)
        })
        .collect();
    found.sort();
    found
}

/// Every skill the binary carries, as `(frontmatter name, path relative to the
/// repository, bytes)`: the contract, `skill/ank.md`, and each method,
/// `skill/<name>.md`. The stub is not among them: it is what `--install`
/// writes, and `ank skills` lists the contract and the methods.
fn catalogue_skills() -> Vec<(String, String, Vec<u8>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut rels = vec!["skill/ank.md".to_string()];
    rels.extend(
        sibling_skills()
            .into_iter()
            .map(|(name, _)| format!("skill/{name}.md")),
    );
    let mut found: Vec<(String, String, Vec<u8>)> = rels
        .into_iter()
        .map(|rel| {
            let bytes = fs::read(root.join(&rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
            let (front, _) = split_skill(&String::from_utf8_lossy(&bytes));
            let name = front
                .lines()
                .find_map(|l| l.strip_prefix("name:"))
                .map(|v| v.trim().to_string())
                .unwrap_or_else(|| panic!("{rel} declares no name"));
            (name, rel, bytes)
        })
        .collect();
    found.sort();
    found
}

/// The binary with standard input closed, `PATH` reduced to `path` and the
/// temporary directory moved to `tmp`, so what `--install` writes lands where
/// this suite sweeps it and the only `npx` it can find is the one put there.
///
/// **Closed on every run, not only on the one that says so**: the verb never
/// reads standard input, and a run that happened to be given one would prove
/// nothing about that.
///
/// A stub written a moment ago can be refused as busy on Linux when another
/// thread of this suite forked while its file was still open for writing. That
/// is the suite's race and not the verb's answer, so it is retried rather than
/// reported.
fn skills_run(args: &[&str], path: &Path, tmp: &Path, record: &Path) -> Output {
    for _ in 0..5 {
        // **From `tmp`, and never from the directory cargo runs the suite in**,
        // which sits inside this repository's corpus: run there, the listing
        // would carry the report a corpus earns (ADR-a8f9c603a0e7), and these
        // tests are about the catalogue a verb prints outside one.
        let mut command = Command::new(env!("CARGO_BIN_EXE_ank"));
        for (name, _) in std::env::vars_os() {
            if agent_detecting(&name.to_string_lossy()) {
                command.env_remove(&name);
            }
        }
        let out = command
            .args(args)
            .current_dir(tmp)
            .env("PATH", path)
            .env("TMPDIR", tmp)
            .env("TMP", tmp)
            .env("TEMP", tmp)
            .env("ANK_STUB_RECORD", record)
            .env_remove("npm_config_yes")
            .stdin(Stdio::null())
            .output()
            .expect("the binary must have been built");
        let busy = String::from_utf8_lossy(&out.stderr).contains("busy");
        if !(out.status.code() == Some(9) && busy) {
            return out;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the stub npx stayed busy through five runs");
}

/// **Whether the `skills` CLI reads `name` as a sign that an agent is running
/// it.** It answers its own selection prompt when it detects one, so a suite run
/// from an agent's session would pass with an argv that asks a human terminal a
/// question nobody answers (GitHub #776). The prefixes are the ones the
/// detection library of `skills` 1.7.6 reads; every run here strips them, so
/// the verb is measured as a human terminal launches it.
fn agent_detecting(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "AI_AGENT",
        "ANTIGRAVITY",
        "AUGMENT_",
        "CLAUDE",
        "CODEX",
        "COPILOT_",
        "COWORK",
        "CURSOR",
        "DEVIN",
        "GEMINI",
        "GITHUB_COPILOT",
        "OPENCODE",
        "REPLIT",
        "REPL_ID",
    ];
    let name = name.to_ascii_uppercase();
    PREFIXES.iter().any(|p| name.starts_with(p))
}

/// The directory `--install` says it wrote, read off its first line.
fn written_directory(stdout: &str) -> PathBuf {
    let first = stdout.lines().next().unwrap_or_default();
    let (_, dir) = first
        .split_once(" skill to ")
        .unwrap_or_else(|| panic!("--install did not say where it wrote:\n{stdout}"));
    PathBuf::from(dir)
}

/// What the stub exits with. Not a code of §4 on purpose: an ank code would let
/// a verb that translated npx's failure into one of its own pass.
const STUB_CODE: i32 = 42;

/// An `npx` in `dir` that records what it was handed into `$ANK_STUB_RECORD`,
/// one `key:value` line each, and exits [`STUB_CODE`]: every argument, the
/// value of `npm_config_yes`, whether the contract's `SKILL.md` was already in
/// the directory it was given, and whether a read from its standard input
/// found anything.
///
/// `npx.cmd` on Windows, because that is what node installs there and what a
/// lookup appending `.exe` alone would miss; a POSIX script elsewhere.
fn stub_npx(dir: &Path) {
    if cfg!(windows) {
        let record = "\"%ANK_STUB_RECORD%\"";
        let mut script = String::from("@echo off\r\n");
        script.push_str(&format!("type nul > {record}\r\n"));
        for n in 1..=5 {
            script.push_str(&format!(
                "if not \"%~{n}\"==\"\" >> {record} echo(arg:%~{n}\r\n"
            ));
        }
        script.push_str(&format!(">> {record} echo(yes:%npm_config_yes%\r\n"));
        script.push_str(&format!(
            "if exist \"%~3\\ank\\SKILL.md\" (>> {record} echo(written:yes) else (>> {record} echo(written:no)\r\n"
        ));
        script.push_str(&format!(
            "set /p _= && (>> {record} echo(stdin:open) || (>> {record} echo(stdin:closed)\r\n"
        ));
        script.push_str(&format!("exit /b {STUB_CODE}\r\n"));
        fs::write(dir.join("npx.cmd"), script).expect("the stub must be writable");
    } else {
        let script = format!(
            "#!/bin/sh\n\
             {{\n\
             for a in \"$@\"; do printf 'arg:%s\\n' \"$a\"; done\n\
             printf 'yes:%s\\n' \"${{npm_config_yes-}}\"\n\
             if [ -f \"$3/ank/SKILL.md\" ]; then echo written:yes; else echo written:no; fi\n\
             if read -r _; then echo stdin:open; else echo stdin:closed; fi\n\
             }} > \"$ANK_STUB_RECORD\"\n\
             exit {STUB_CODE}\n"
        );
        let path = dir.join("npx");
        fs::write(&path, script).expect("the stub must be writable");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("the stub must be made executable");
        }
    }
}

/// **Six lines, one per skill in the tree, each carrying what its file
/// declares.** Through the binary, with no repository and no `PATH`: the verb
/// answers about what the build read, so it has to answer from a directory
/// that holds nothing at all.
#[test]
fn ank_skills_prints_one_line_per_skill_it_carries() {
    let empty = scratch::dir("skills-list");
    let out = skills_run(&["skills"], &empty, &empty, &empty.join("record"));
    assert_eq!(
        out.status.code(),
        Some(0),
        "ank skills: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let lines: Vec<&str> = stdout.lines().collect();
    let skills = catalogue_skills();
    assert_eq!(skills.len(), 7, "the tree holds {} skills", skills.len());
    assert_eq!(
        lines.len(),
        skills.len(),
        "one line per skill under skill/:\n{stdout}"
    );
    for (name, rel, bytes) in &skills {
        let (front, _) = split_skill(&String::from_utf8_lossy(bytes));
        let description = front
            .lines()
            .find_map(|l| l.strip_prefix("description:"))
            .map(str::trim)
            .unwrap_or_else(|| panic!("{rel} declares no description"));
        let revision = declared_revision(&front)
            .unwrap_or_else(|| panic!("{rel} declares no metadata.revision"));
        let line = lines
            .iter()
            .find(|l| l.split_whitespace().next() == Some(name.as_str()))
            .unwrap_or_else(|| panic!("no line names {name}:\n{stdout}"));
        assert!(
            line.contains(&revision) && line.contains(description),
            "the line for {name} does not carry the revision {revision} and the \
             description {rel} declares:\n{line}"
        );
    }
}

/// **Outside a corpus, the catalogue and no counts**, in both renderings: the
/// listing above is one line per skill and nothing beneath it, and the document
/// carries the same skills with `counted` false and no method rows. `--install`
/// has no document to give, since npx writes to the same stdout, and says so.
#[test]
fn ank_skills_json_outside_a_corpus_carries_the_catalogue_and_no_counts() {
    let empty = scratch::dir("skills-json");
    let out = skills_run(&["skills", "--json"], &empty, &empty, &empty.join("record"));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: serde_yaml::Value = serde_yaml::from_str(&stdout).expect("a JSON document");
    assert_eq!(doc["counted"].as_bool(), Some(false), "{stdout}");
    assert_eq!(
        doc["methods"].as_sequence().map(Vec::len),
        Some(0),
        "{stdout}"
    );
    let mut names: Vec<String> = doc["skills"]
        .as_sequence()
        .expect("skills is an array")
        .iter()
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    let mut expected: Vec<String> = catalogue_skills().into_iter().map(|(n, _, _)| n).collect();
    expected.sort();
    assert_eq!(names, expected, "{stdout}");

    let out = skills_run(
        &["skills", "--install", "--json"],
        &empty,
        &empty,
        &empty.join("record"),
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// **`--install` writes the stub alone, hands the directory to npx, and exits with
/// npx's code.** The stub is what proves the argv, and what it records is read
/// back rather than the code that builds the command: `skills`, `add`, the
/// directory and `-y`, which answers the selection prompt the skills CLI
/// otherwise refuses without a terminal (GitHub #776), run with no variable
/// that would let it detect an agent instead; `npm_config_yes` set; the files already
/// written when npx started; and a standard input that answered nothing.
///
/// Every embedded body is compared byte for byte with the tree's file here,
/// through the only door by which the bytes leave the binary.
#[test]
fn ank_skills_install_runs_npx_on_the_directory_it_wrote() {
    let bin = scratch::dir("skills-stub-bin");
    let tmp = scratch::dir("skills-stub-tmp");
    let record = scratch::path("skills-stub-record");
    stub_npx(&bin);

    let out = skills_run(&["skills", "--install"], &bin, &tmp, &record);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert_eq!(
        out.status.code(),
        Some(STUB_CODE),
        "the verb's exit code is the stub's:\nstdout: {stdout}\nstderr: {stderr}"
    );

    let dir = written_directory(&stdout);
    assert!(
        dir.starts_with(&tmp),
        "{} is not under the temporary directory the verb was given, {}",
        dir.display(),
        tmp.display()
    );

    let recorded = fs::read_to_string(&record)
        .unwrap_or_else(|e| panic!("the stub never ran ({e}):\n{stdout}\n{stderr}"));
    let args: Vec<&str> = recorded
        .lines()
        .filter_map(|l| l.strip_prefix("arg:"))
        .collect();
    assert_eq!(
        args,
        ["skills", "add", dir.to_string_lossy().as_ref(), "-y"],
        "the argv npx received:\n{recorded}"
    );
    for fact in ["yes:1", "written:yes", "stdin:closed"] {
        assert!(
            recorded.lines().any(|l| l.trim_end() == fact),
            "the stub did not record {fact}:\n{recorded}"
        );
    }

    // **One directory, holding the stub alone** (ADR-cfc74e53a744): nothing
    // installed carries what a release changes.
    let mut written: Vec<String> = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap_or_else(|e| panic!("{}: {e}", d.display())) {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                written.push(path.strip_prefix(&dir).unwrap().display().to_string());
            }
        }
    }
    let one = PathBuf::from("ank").join("SKILL.md").display().to_string();
    assert_eq!(
        written,
        [one],
        "--install writes one directory holding one file"
    );
    let bytes = fs::read(dir.join("ank").join("SKILL.md")).unwrap();
    let tree =
        fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skill/SKILL.md")).unwrap();
    assert!(
        bytes == tree,
        "ank/SKILL.md is not byte for byte skill/SKILL.md"
    );
    let skills = manifest_skills();
    assert_eq!(skills.len(), 1, "the manifest lists the stub alone");
}

/// **No node on `PATH` is not a failure.** The directory is written and stays,
/// and the verb prints it with the command to run later, and exits 0.
#[test]
fn ank_skills_install_without_node_prints_the_directory_and_the_command() {
    let bin = scratch::dir("skills-no-node-bin");
    let tmp = scratch::dir("skills-no-node-tmp");
    let out = skills_run(
        &["skills", "--install"],
        &bin,
        &tmp,
        &scratch::path("skills-no-node-record"),
    );
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dir = written_directory(&stdout);
    assert!(
        dir.join("ank").join("SKILL.md").is_file(),
        "the directory it printed holds no skill: {}",
        dir.display()
    );
    assert!(
        stdout
            .lines()
            .any(|l| l.trim() == format!("npx skills add {}", dir.display())),
        "the command to run later is not printed:\n{stdout}"
    );
}

// ---------------------------------------------------------------------------
// The licence, discovered rather than listed (ADR-534c7a3e6cf8)
// ---------------------------------------------------------------------------

/// Every manifest in the tree that declares a licence, found by walking rather
/// than by a list somebody keeps.
///
/// **A list is what let this drift.** TASK-47beb64fd204 swept the tree when
/// the relicensing landed, and its criterion was met: every one of the eleven
/// files it enumerated said Apache-2.0. `.claude-plugin/plugin.json` was not
/// among the eleven, so it went on declaring `GPL-3.0-only` for thirteen days,
/// in the one place a person installing the plugin reads a licence.
/// Nothing noticed, because nothing was looking at anything but the list.
///
/// So this walks. A manifest added tomorrow is held to the same answer without
/// anyone remembering to enrol it, which is the property the list did not have.
fn declared_licences() -> Vec<(String, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            // Not build output, not vendored code, and not the corpus: `.ank/`
            // records what the licence *was*, and that history is the thing the
            // relicensing is careful to keep (ADR-534c7a3e6cf8).
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | ".git" | ".ank") {
                    stack.push(path);
                }
                continue;
            }
            let text = match name.as_str() {
                "Cargo.toml" | "package.json" | "plugin.json" => match fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(_) => continue,
                },
                _ => continue,
            };
            for line in text.lines() {
                let line = line.trim();
                // A declaration, never a comment about one: the manifests carry
                // prose explaining what the licence used to be, and that prose
                // is correct and stays.
                if line.starts_with("//") || line.starts_with('#') {
                    continue;
                }
                let declared = line
                    .strip_prefix("license = \"")
                    .or_else(|| line.strip_prefix("\"license\": \""))
                    .and_then(|rest| rest.split('"').next());
                if let Some(value) = declared {
                    let shown = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .to_string();
                    found.push((shown, value.to_string()));
                }
            }
        }
    }
    found.sort();
    found
}

/// **Every declaration in the tree says Apache-2.0** (ADR-534c7a3e6cf8).
#[test]
fn every_manifest_declares_the_ratified_licence() {
    let found = declared_licences();
    assert!(
        !found.is_empty(),
        "no licence declaration was found at all, so this test is asserting nothing"
    );
    let wrong: Vec<_> = found.iter().filter(|(_, v)| v != "Apache-2.0").collect();
    assert!(
        wrong.is_empty(),
        "ADR-534c7a3e6cf8 holds this tree to Apache-2.0 whole, and these \
         still say otherwise: {wrong:#?}"
    );
}

/// **Every LICENSE in the tree names the owner rather than the placeholder.**
///
/// The Apache appendix ships as `Copyright [yyyy] [name of copyright owner]`,
/// which is a template for the reader to fill and not a notice. Left as it
/// came, the licence GitHub renders at the root of the repository asserts a
/// copyright for nobody, in the one place most people ever look. There are four
/// copies of the text in this tree, and they are found by walking rather than
/// listed, for the reason ADR-534c7a3e6cf8 gives when it stops maintaining a
/// list of channels of its own.
#[test]
fn every_licence_text_names_its_copyright_owner() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | ".git" | ".ank") {
                    stack.push(path);
                }
            } else if name == "LICENSE" {
                let text = fs::read_to_string(&path).unwrap_or_default();
                found.push((
                    path.strip_prefix(&root).unwrap_or(&path).to_path_buf(),
                    text,
                ));
            }
        }
    }
    assert!(
        !found.is_empty(),
        "no LICENSE was found at all, so this test is asserting nothing"
    );
    for (path, text) in &found {
        assert!(
            !text.contains("[name of copyright owner]"),
            "{} still carries the unfilled Apache placeholder",
            path.display()
        );
        assert!(
            text.contains("Copyright 2026 Sean Lamet"),
            "{} names no copyright owner",
            path.display()
        );
    }
}

/// **And the copyright is asserted somewhere a reader can find it.**
///
/// Apache-2.0 propagates attribution through notices, and the licence text at
/// the root carries the unfilled `[name of copyright owner]` of the appendix,
/// which is the verbatim text and not a notice. `NOTICE` is where the claim
/// lives, and it is what a redistributor is asked to keep.
#[test]
fn the_copyright_is_asserted_in_a_notice() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let notice = fs::read_to_string(root.join("NOTICE"))
        .expect("NOTICE must exist: it is where the copyright is asserted");
    assert!(
        notice.contains("Sean Lamet"),
        "NOTICE names no copyright owner:\n{notice}"
    );
    assert!(
        notice.contains("Apache License"),
        "NOTICE does not name the licence it notices:\n{notice}"
    );
}

// ---------------------------------------------------------------------------
// The historical boundary, stated the same way wherever it is stated
// (ADR-534c7a3e6cf8)
// ---------------------------------------------------------------------------

/// The boundary, measured at the tags: 0.3.0 is the last release distributed
/// under GPL-3.0-only and 0.4.0 the first under Apache-2.0. Stated here in one
/// window, so the walk below reads this file too and holds it to its own rule.
const LAST_COPYLEFT_RELEASE: &str = "0.3.0";
const FIRST_APACHE_RELEASE: &str = "0.4.0";

/// Every `N.N.N` in a line, which is what a release is called in prose here.
fn release_versions(line: &str) -> Vec<String> {
    let bytes: Vec<char> = line.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() || (i > 0 && bytes[i - 1] == '.') {
            i += 1;
            continue;
        }
        let start = i;
        let mut dots = 0;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == '.') {
            if bytes[i] == '.' {
                if i + 1 >= bytes.len() || !bytes[i + 1].is_ascii_digit() {
                    break;
                }
                dots += 1;
            }
            i += 1;
        }
        if dots == 2 {
            found.push(bytes[start..i].iter().collect::<String>());
        }
    }
    found
}

/// Every line in the tree that names a release close enough to the word `GPL`
/// to be read as saying when the copyleft era ended.
///
/// A window of two lines either side, because the sentence wraps and a
/// paragraph is not a line. `crates/ank-cli/Cargo.toml` declares a package
/// version eleven lines above its licence comment and is untouched by that
/// distance, which is the point of a window rather than a whole file: a
/// manifest names its own version for reasons that have nothing to do with
/// this, and so do `install.sh`, `install.ps1` and `release.yml`.
///
/// Returned as `(path, line number, versions named, the line)`.
fn boundary_statements() -> Vec<(String, usize, Vec<String>, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            // The same exclusions the licence walk above uses, and for the same
            // reason: `.ank/` records what the licence *was*, and that history
            // is the thing the relicensing is careful to keep.
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | ".git" | ".ank") {
                    stack.push(path);
                }
                continue;
            }
            // Not a list of extensions: a file that is not text fails to decode
            // and is skipped, so a format nobody thought of is still read.
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let lines: Vec<&str> = text.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let versions = release_versions(line);
                if versions.is_empty() {
                    continue;
                }
                let lo = i.saturating_sub(2);
                let hi = (i + 3).min(lines.len());
                if !lines[lo..hi].iter().any(|l| l.contains("GPL")) {
                    continue;
                }
                let shown = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                found.push((shown, i + 1, versions, line.trim().to_string()));
            }
        }
    }
    found.sort();
    found
}

/// **Wherever the tree says when the copyleft era ended, it says the same
/// thing, and it says both ends of it** (ADR-534c7a3e6cf8).
///
/// The sentence is not decoration. The relicensing is prospective, so a release
/// received under the old terms stays available under them, and the notice is
/// how its recipient learns they are owed that. A boundary drawn one release
/// early silently writes those recipients out of a guarantee they hold.
///
/// It was drawn one release early. `NOTICE` put the end of the copyleft era at
/// 0.2.0, and `npm/ank/README.md` said "until 0.3.0", which a reader cannot
/// settle either way. Measured at the tags rather than read from the prose:
/// `git show v0.3.0:LICENSE` is the GNU General Public License version 3, and
/// so is v0.2.0's, while `git show v0.4.0:LICENSE` is the Apache License; every
/// manifest at each tag agrees with its own LICENSE.
///
/// Nothing was looking. `declared_licences()` above walks manifests for the
/// licence they declare *now*, which is a different claim entirely -- it would
/// stay green with the date of the change stated wrongly in every document in
/// the tree.
///
/// So both ends are required, not just the correct one. A statement naming only
/// the last release under the old licence can be read as inclusive or exclusive
/// of it, and the two documents that carried this were read the two different
/// ways. Naming the first release under the new licence as well leaves no
/// reading in which they disagree.
#[test]
fn the_relicensing_boundary_is_stated_the_same_way_everywhere() {
    let statements = boundary_statements();

    let wrong: Vec<_> = statements
        .iter()
        .filter(|(_, _, versions, _)| {
            versions
                .iter()
                .any(|v| v != LAST_COPYLEFT_RELEASE && v != FIRST_APACHE_RELEASE)
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{LAST_COPYLEFT_RELEASE} is the last release distributed under \
         GPL-3.0-only and {FIRST_APACHE_RELEASE} the first under Apache-2.0, \
         measured at the tags. These say otherwise: {wrong:#?}"
    );

    let mut files: Vec<String> = statements.iter().map(|(p, _, _, _)| p.clone()).collect();
    files.sort();
    files.dedup();
    for file in &files {
        let named: Vec<&str> = statements
            .iter()
            .filter(|(p, _, _, _)| p == file)
            .flat_map(|(_, _, versions, _)| versions.iter().map(|v| v.as_str()))
            .collect();
        assert!(
            named.contains(&LAST_COPYLEFT_RELEASE) && named.contains(&FIRST_APACHE_RELEASE),
            "{file} says when the licence changed but names only {named:?}: a \
             boundary given as one release can be read as including it or not, \
             and both readings were taken. Name {LAST_COPYLEFT_RELEASE} as the \
             last under GPL-3.0-only and {FIRST_APACHE_RELEASE} as the first \
             under Apache-2.0."
        );
    }

    // A recipient of a copyleft release reads one of these two, and neither is
    // allowed to fall silent: an assertion over an empty walk passes.
    for document in ["NOTICE", "npm/ank/README.md"] {
        assert!(
            files.iter().any(|f| f == document),
            "{document} no longer states when the licence changed, so the \
             guarantee owed to whoever received a GPL-3.0-only release is not \
             written down there. Found statements in: {files:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// `ank skills <name>`: the binary serves a skill whole (TASK-b79fa61e90bd)
// ---------------------------------------------------------------------------

/// The binary in `cwd`, with `HC_TERMINAL_ID` set to `terminal` or removed:
/// the suite may itself run inside a herdr-core terminal, and what the contract
/// prints depends on that variable and on nothing else in the environment.
fn named_run(args: &[&str], cwd: &Path, terminal: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ank"));
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    match terminal {
        Some(id) => command.env("HC_TERMINAL_ID", id),
        None => command.env_remove("HC_TERMINAL_ID"),
    };
    command.output().expect("the binary must have been built")
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// The contract as the binary prints it, outside a herdr-core terminal.
fn printed_contract() -> String {
    let out = named_run(
        &["skills", "ank"],
        Path::new(env!("CARGO_MANIFEST_DIR")),
        None,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout_of(&out)
}

/// `ank help`, printed by the binary.
fn printed_help() -> String {
    stdout_of(&named_run(
        &["help"],
        Path::new(env!("CARGO_MANIFEST_DIR")),
        None,
    ))
}

/// **Every skill, by either of its names, inside a corpus and outside one.** A
/// sibling's body is printed exactly as its file holds it below the
/// frontmatter; the contract's is the one the binary completes, so it is held to
/// carrying every paragraph of its file that is prose.
#[test]
fn ank_skills_name_prints_each_skill_by_either_name_inside_and_outside_a_corpus() {
    let outside = scratch::dir("skills-named");
    let inside = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let skills = catalogue_skills();
    let mut shorts: Vec<String> = Vec::new();
    for (name, rel, bytes) in &skills {
        let (_, body) = split_skill(&String::from_utf8_lossy(bytes));
        let short = name.strip_prefix("ank-").unwrap_or(name).to_string();
        shorts.push(short.clone());
        for spelling in [name.as_str(), short.as_str()] {
            for cwd in [&outside, &inside] {
                let out = named_run(&["skills", spelling], cwd, None);
                assert_eq!(
                    out.status.code(),
                    Some(0),
                    "ank skills {spelling} in {}: {}",
                    cwd.display(),
                    String::from_utf8_lossy(&out.stderr)
                );
                let printed = stdout_of(&out);
                if name == "ank" {
                    for paragraph in body.split("\n\n").filter(|p| {
                        !p.starts_with("```") && !p.contains("ank-herdr") && !p.trim().is_empty()
                    }) {
                        assert!(
                            printed.contains(paragraph.trim()),
                            "ank skills {spelling} lost a paragraph of {rel}:\n{paragraph}"
                        );
                    }
                } else {
                    assert_eq!(
                        printed, body,
                        "ank skills {spelling} is not the body of {rel}"
                    );
                }
            }
        }
    }
    shorts.sort();
    assert_eq!(
        shorts,
        ["ank", "diagnose", "drift", "herdr", "loop", "plan", "tdd"],
        "the skills the tree holds"
    );
}

#[test]
fn ank_skills_name_refuses_a_name_the_binary_does_not_carry_naming_the_ones_it_does() {
    let outside = scratch::dir("skills-unknown");
    for name in ["ank-nothing", "nothing", "contract"] {
        let out = named_run(&["skills", name], &outside, None);
        assert_eq!(out.status.code(), Some(7), "ank skills {name}");
        let err = String::from_utf8_lossy(&out.stderr);
        for carried in [
            "ank",
            "ank-diagnose",
            "ank-drift",
            "ank-herdr",
            "ank-loop",
            "ank-plan",
            "ank-tdd",
        ] {
            assert!(
                err.contains(carried),
                "the refusal does not name {carried}:\n{err}"
            );
        }
        assert!(stdout_of(&out).is_empty(), "a refusal printed a skill");
    }
}

/// The lines of `ank help` that belong to a verb's entry: its usage line and the
/// summary lines beneath it.
fn help_entries(help: &str) -> Vec<Vec<String>> {
    let mut entries: Vec<Vec<String>> = Vec::new();
    for line in help.lines() {
        if line.starts_with("ank ") {
            entries.push(vec![line.to_string()]);
        } else if line.starts_with(' ') {
            if let Some(last) = entries.last_mut() {
                last.push(line.to_string());
            }
        }
    }
    entries
}

/// **The verbs the contract prints are `ank help`'s own lines, byte for byte**,
/// a whole entry at a time, and the tree holds them nowhere: a table written
/// into a skill is a second copy, and the one that goes stale.
#[test]
fn the_verbs_the_contract_prints_are_the_lines_help_prints_and_skill_holds_none() {
    let help = printed_help();
    let contract = printed_contract();
    let entries = help_entries(&help);
    let mut printed = 0;
    let lines: Vec<&str> = contract.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("ank ") && line.contains("  ") {
            let entry = entries.iter().find(|e| e[0] == line).unwrap_or_else(|| {
                panic!("the contract prints a verb line help does not:\n{line}")
            });
            for (n, expected) in entry.iter().enumerate() {
                assert_eq!(
                    lines.get(i + n).copied(),
                    Some(expected.as_str()),
                    "the entry for {line}"
                );
            }
            printed += 1;
            i += entry.len();
        } else {
            i += 1;
        }
    }
    for verb in [
        "context", "claim", "show", "log", "done", "release", "new", "find", "review", "graph",
        "check", "amend", "scope", "status",
    ] {
        assert!(
            contract
                .lines()
                .any(|l| l.starts_with(&format!("ank {verb} "))),
            "the contract prints no help line for {verb}:\n{contract}"
        );
    }
    assert!(printed >= 14, "{printed} verb entries printed");

    for (_, rel, bytes) in catalogue_skills() {
        let text = String::from_utf8_lossy(&bytes);
        for entry in &entries {
            for line in entry {
                assert!(
                    !text.lines().any(|l| l.trim() == line.trim()),
                    "{rel} holds a line of ank help, a second copy of its table:\n{line}"
                );
            }
        }
    }
}

#[test]
fn the_contract_names_herdr_only_inside_a_herdr_core_terminal() {
    let outside = scratch::dir("skills-herdr");
    let without = stdout_of(&named_run(&["skills", "ank"], &outside, None));
    assert!(
        !without.contains("herdr"),
        "named outside a herdr-core terminal:\n{without}"
    );
    let with = stdout_of(&named_run(&["skills", "ank"], &outside, Some("t1")));
    assert!(
        with.contains("ank-herdr"),
        "not named inside a herdr-core terminal:\n{with}"
    );
    let empty = stdout_of(&named_run(&["skills", "ank"], &outside, Some("")));
    assert!(
        !empty.contains("herdr"),
        "an empty HC_TERMINAL_ID is no terminal:\n{empty}"
    );
}

#[test]
fn help_ends_on_the_line_naming_the_contract() {
    let help = printed_help();
    let last = help.lines().last().expect("help prints something");
    assert!(last.starts_with("ank skills ank"), "help ends on {last:?}");
}

/// The MCP surface is generated from the verb table, so the name reaches it as
/// the tool's one argument; and `--json`, which every MCP call passes, answers
/// the skill as a document.
#[test]
fn ank_skills_name_json_carries_the_skill_whole() {
    let outside = scratch::dir("skills-named-json");
    let out = named_run(&["skills", "tdd", "--json"], &outside, None);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc: serde_yaml::Value = serde_yaml::from_str(&stdout_of(&out)).expect("a JSON document");
    assert_eq!(doc["name"].as_str(), Some("ank-tdd"));
    let (front, body) = split_skill(&repo_file("skill/tdd.md"));
    assert_eq!(doc["body"].as_str(), Some(body.as_str()));
    assert_eq!(
        doc["revision"].as_str(),
        declared_revision(&front).as_deref()
    );
    assert!(doc["description"]
        .as_str()
        .is_some_and(|d| d.starts_with("Drive")));
}

// ---------------------------------------------------------------------------
// When to run `ank recall`, and how to ask it (TASK-ec90076485f1)
// ---------------------------------------------------------------------------

/// The contract as printed, cut to the `Orient first:` section: from that
/// heading to the next one, `Execute:`.
fn orient_section(contract: &str) -> String {
    let start = contract
        .find("Orient first:")
        .unwrap_or_else(|| panic!("the contract prints no orient section:\n{contract}"));
    let rest = &contract[start..];
    let end = rest
        .find("\nExecute:")
        .unwrap_or_else(|| panic!("the orient section never ends:\n{rest}"));
    rest[..end].to_string()
}

/// `ank skills <name>` as the binary prints it, outside a herdr-core terminal.
fn printed_skill(name: &str) -> String {
    let out = named_run(
        &["skills", name],
        Path::new(env!("CARGO_MANIFEST_DIR")),
        None,
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout_of(&out)
}

/// **recall is an orient verb, printed with the entry `ank help` prints.** The
/// line is the binary's own, so this asserts the place: the whole entry sits
/// between `Orient first:` and `Execute:`.
#[test]
fn the_contract_prints_recall_among_the_orient_verbs_as_help_prints_it() {
    let help = printed_help();
    let entry = help_entries(&help)
        .into_iter()
        .find(|e| e[0].starts_with("ank recall "))
        .unwrap_or_else(|| panic!("ank help prints no entry for recall:\n{help}"))
        .join("\n");
    let orient = orient_section(&printed_contract());
    assert!(
        orient.contains(&entry),
        "the orient section does not print recall's help entry:\n{entry}\n\n{orient}"
    );
}

/// **When to run it, how to ask, and what the answer is worth**, said in the
/// orient section where the verb is listed: before the first edit of a claimed
/// task and when a finding surprises; three formulations, one in the project's
/// own words; and the result binds nothing (ADR-62243a3a8ab5).
#[test]
fn the_contract_says_when_to_run_recall_how_to_ask_it_and_that_it_binds_nothing() {
    let orient = orient_section(&printed_contract());
    let prose: String = orient
        .lines()
        .filter(|l| !l.starts_with("ank ") && !l.starts_with(' '))
        .collect::<Vec<_>>()
        .join(" ");
    for token in [
        "ank recall",
        "before the first edit",
        "surprises",
        "three formulations",
        "words this project",
        "binds nothing",
    ] {
        assert!(
            prose.contains(token),
            "the orient section's prose does not say {token:?}:\n{prose}"
        );
    }
}

/// **The diagnose loop asks recall before it forms a hypothesis**: the step
/// printed just above `hypothesise` is recall's, and the skill names the verb.
#[test]
fn the_diagnose_loop_runs_recall_as_the_step_before_the_hypothesis() {
    let text = printed_skill("diagnose");
    let steps: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("    ") && !l.trim().is_empty())
        .collect();
    let at = steps
        .iter()
        .position(|l| l.trim_start().starts_with("hypothesise"))
        .unwrap_or_else(|| panic!("the diagnose loop has no hypothesise step:\n{text}"));
    assert!(at > 0, "hypothesise opens the loop:\n{text}");
    assert!(
        steps[at - 1].trim_start().starts_with("recall"),
        "the step before hypothesise is {:?}, and recall's is expected",
        steps[at - 1]
    );
    assert!(
        text.contains("ank recall"),
        "diagnose never names ank recall"
    );
}

/// The words of one shell command line, double quotes grouping, as a shell
/// would hand them to the binary.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ' ' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                word.push(c);
                started = true;
            }
        }
    }
    assert!(!quoted, "an unclosed quote in {line:?}");
    if started {
        words.push(word);
    }
    words
}

/// **Every recall a skill writes out runs as written.** Each indented line of
/// the contract and of diagnose that opens with `ank recall` is run through the
/// binary in this repository: it answers at exit 0, and its first line says
/// that nothing it prints binds.
#[test]
fn every_recall_the_skills_write_out_runs_as_written() {
    let mut ran = 0;
    for name in ["ank", "diagnose"] {
        let text = printed_skill(name);
        for line in text.lines() {
            let command = line.trim_start();
            if !(line.starts_with("    ") && command.starts_with("ank recall ")) {
                continue;
            }
            let words = shell_words(command);
            let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
            let out = named_run(&args, Path::new(env!("CARGO_MANIFEST_DIR")), None);
            assert_eq!(
                out.status.code(),
                Some(0),
                "`{command}` from ank skills {name}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let page = stdout_of(&out);
            let first = page.lines().next().unwrap_or_default();
            assert!(
                first.contains("bind"),
                "`{command}` opens on {first:?}, and recall's page opens saying nothing binds"
            );
            ran += 1;
        }
    }
    assert!(
        ran >= 2,
        "{ran} recall commands written out in the contract and diagnose"
    );
}
