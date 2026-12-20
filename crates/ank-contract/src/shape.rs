//! The shape of the document a verb returns (ADR-6fd69efb629c).
//!
//! `ank help --json` already told a client what it could *send* — the verbs, the
//! flags, the refusals and their codes. What it could not tell it is what comes
//! *back*, and that is the half a typed client needs most: a caller can discover
//! the flags by being refused, and cannot discover a field by being given it,
//! because it has to know the name before it can look.
//!
//! **Declared, and rendered from the declaration.** The description is generated
//! out of this rather than written beside the code, for the reason the verb table
//! is: a description maintained by hand is a description that will disagree with
//! the code, and the disagreement lands on whoever wrote the client, days later,
//! as a bug they cannot see from their side.
//!
//! **A declaration alone would still drift**, so it does not stand alone: the
//! conformance test walks every fixture in `tests/golden-json/` against the
//! declaration for its verb, and a shape that changes without its fixture
//! changing — or a fixture that changes without its declaration — is a failing
//! test. That is ADR-6fd69efb629c's clause, and it is what makes this data a
//! contract rather than documentation.
//!
//! **Deliberately not JSON Schema.** What the documents need is names, types,
//! nullability and nesting; a schema language would also bring validation
//! vocabulary nothing here emits, and a dependency to read it. §13 spends a
//! dependency only on necessity, and this is four `const` types.

/// One document a verb can return.
///
/// A verb usually has one, and three have two — because they genuinely answer
/// two different questions and say so with two different documents, not because
/// a field wanders. `config <key>` reads and `config <key> <value>` writes;
/// `log <id>` reads and `log <id> <message>` appends; `show` over a task carries
/// the `blocked_by` edges and over an ADR does not, since a document carrying
/// them empty would be answering a question nobody asked.
///
/// Declaring the union instead, with the differing fields marked absent-able,
/// would have described a document no call ever returns and left the client to
/// work out which halves go together — which is the discovery this whole
/// description exists to spare it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    /// The call that returns it, `None` when the verb returns only one document.
    ///
    /// Prose rather than a flag pattern: what separates two documents is which
    /// question was asked, and the caller already knows which it asked.
    pub when: Option<&'static str>,
    pub fields: &'static [Field],
}

/// The verb's only document.
pub const fn one(fields: &'static [Field]) -> Shape {
    Shape { when: None, fields }
}

/// One of several documents, named by the call that returns it.
pub const fn when(when: &'static str, fields: &'static [Field]) -> Shape {
    Shape {
        when: Some(when),
        fields,
    }
}

/// One field of a document, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub ty: Type,
    /// Whether the value may be JSON `null`.
    ///
    /// Its own flag rather than a `Type` variant, because it is orthogonal to
    /// the type and load-bearing on its own: `null` and `""` are different
    /// answers, and §4 already says so — an absent branch on a detached HEAD is
    /// not the empty string. A client that treats a nullable string as a string
    /// crashes on the first detached HEAD it meets.
    pub nullable: bool,
}

/// What a field holds.
///
/// Structural and not semantic: `Str` covers an id, a title and a path alike.
/// A type that said "entity id" would be describing the corpus rather than the
/// document, and the corpus has `ank show` for that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Str,
    /// Any JSON number. The counts are `usize`, the versions `u64` and the exit
    /// codes `i32`, and no client should have to care which.
    Num,
    Bool,
    /// An array of strings.
    Strings,
    /// A nested document with these fields.
    Object(&'static [Field]),
    /// An array of documents, each with these fields.
    Array(&'static [Field]),
    /// An array of documents, each of which is exactly one of these shapes,
    /// named by its `when` (TASK-a28199e148a1).
    ///
    /// For an array whose rows are documents of different kinds -- `show` over
    /// a task and an ADR returns both pages -- where one shape would have to be
    /// the union with the differing fields marked absent-able, the description
    /// [`Shape`] already refuses: a client would be left to work out which
    /// halves go together. Each alternative is declared whole instead, and
    /// `help --json` names the one every row under it belongs to.
    OneOf(&'static [Shape]),
    /// A value whose JSON type is stated by the document rather than by the
    /// shape: a string field named `type` beside it, one of `integer`,
    /// `boolean`, `string` or `list`, says which (GitHub #784). The type a
    /// configuration key holds is the key's, and one shape lists every key.
    Any,
}

impl Type {
    /// The word `help --json` prints for it.
    ///
    /// The nested fields are rendered beside it rather than inside this name, so
    /// that a client reads one vocabulary of six words and finds the structure
    /// where structure belongs.
    pub const fn name(self) -> &'static str {
        match self {
            Type::Str => "string",
            Type::Num => "number",
            Type::Bool => "boolean",
            Type::Strings => "string[]",
            Type::Object(_) => "object",
            Type::Array(_) | Type::OneOf(_) => "object[]",
            Type::Any => "any",
        }
    }

    /// The fields of a nested shape, empty for a scalar and for [`Type::OneOf`],
    /// whose fields belong to each alternative and are read from
    /// [`Type::alternatives`].
    pub const fn fields(self) -> &'static [Field] {
        match self {
            Type::Object(f) | Type::Array(f) => f,
            _ => &[],
        }
    }

    /// The shapes a row of a [`Type::OneOf`] may take, empty for every other
    /// type.
    pub const fn alternatives(self) -> &'static [Shape] {
        match self {
            Type::OneOf(shapes) => shapes,
            _ => &[],
        }
    }
}

/// A required field.
pub const fn f(name: &'static str, ty: Type) -> Field {
    Field {
        name,
        ty,
        nullable: false,
    }
}

/// A field whose value may be `null`.
pub const fn opt(name: &'static str, ty: Type) -> Field {
    Field {
        name,
        ty,
        nullable: true,
    }
}

/// The refusal document's inner object, under `error` (ADR-4d9fb7375dc1).
///
/// Not a verb's shape: every verb can refuse, and the document goes to
/// standard error, where no verb's answer does. Declared here because the
/// shape is part of the versioned contract all the same.
pub const REFUSAL: &[Field] = &[
    f("code", Type::Num),
    f("name", Type::Str),
    f("message", Type::Str),
    f("next", Type::Strings),
    opt("subject", Type::Str),
];

/// A warning's inner object, under `warning`: the refusal's fields without the
/// two a warning has no value for.
pub const WARNING: &[Field] = &[
    f("message", Type::Str),
    f("next", Type::Strings),
    opt("subject", Type::Str),
];
