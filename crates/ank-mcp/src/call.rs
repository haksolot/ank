//! Running a verb, which means running **the binary** and not a copy of it.
//!
//! **The passthrough spawns `ank`.** That is the whole design and it is not
//! convenience: this repository already argues the point in its golden harness,
//! where every fixture is "captured from the process and never from a function,
//! because what §4 promises is what leaves the process". A surface that spawns
//! inherits every refusal, every exit code, every stderr warning and every
//! `--json` document by construction. A surface that linked `ank-cli` would
//! re-derive them, and anything re-derived can differ.
//!
//! So there is no dispatch here. There is an argv, built from the table, and a
//! process.
//!
//! **The binary a call runs is this process itself**, and [`Address::exe`]
//! carries it. This used to be a search: `ank-mcp` was a second file, so the
//! `ank` it wanted was the copy beside it, then `PATH`, with `ANK_BIN` to
//! override both. Every branch of that search existed because a sibling had to
//! *find* the binary it was released with, and getting it wrong silently was the
//! worst failure available here -- a server answering out of a different build
//! than the one beside it, reporting verbs the installed CLI does not have.
//!
//! A verb has no such question to ask. `ank mcp` *is* the binary, so
//! `std::env::current_exe()` in the dispatch answers it exactly, and the search,
//! the fallback and the override are gone along with the failure they could have
//! had. That is the whole of what folding the file changed here
//! (ADR-fd98f4bc6dea).
//!
//! [`Address::exe`]: crate::Address::exe

use crate::Address;
use ank_contract::json::Obj;
use ank_contract::{CommandSpec, ExitCode};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// What one call produced.
pub struct Outcome {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Outcome {
    /// Whether the call refused. A refusal is a fact about the corpus, and it is
    /// reported to the client as an error result carrying the code rather than as
    /// a protocol error: the request was well formed and the answer is no.
    pub fn refused(&self) -> bool {
        self.code != ExitCode::Ok.code()
    }

    /// The MCP result. `structuredContent` carries the document the verb
    /// returned, when it returned one, and `content` the same bytes as text for
    /// a client that reads only that, and `isError` says a refusal happened without hiding what it was.
    ///
    /// The exit code is always present, including on success, because a caller
    /// that has to branch on it should not have to tell absence from zero. `check`
    /// exits 8 with findings and that is not a failure of the call.
    pub fn to_result(&self) -> String {
        // **A refusal's document is on stderr** (ADR-4d9fb7375dc1): under
        // `--json` the binary leaves stdout empty and writes one line keyed
        // `error`, beside any warnings keyed `warning`. That line is the
        // answer here, as text and as structure both.
        let refusal = match self.stdout.trim().is_empty() {
            true => self.stderr.lines().find(|l| is_refusal(l)),
            false => None,
        };
        let text = match (refusal, self.stdout.trim().is_empty()) {
            (Some(line), _) => line.trim(),
            (None, true) => self.stderr.trim(),
            (None, false) => self.stdout.trim(),
        };
        let block = Obj::new().str("type", "text").str("text", text).finish();
        let mut doc = Obj::new()
            .array("content", [block])
            .bool("isError", self.refused())
            .num("exitCode", self.code);
        // **The document itself, beside its text** (GitHub #781), so a client
        // does not parse JSON out of a string. Only when stdout is one JSON
        // object, which is what `--json` answers, or when stderr carries the
        // refusal document; a verb whose answer is not a document (`hooks run`
        // prints the harness's own bytes) carries none rather than a guess.
        // The text block stays, byte for byte, for a client that reads only
        // that.
        // Written back compact rather than pasted: a message is one line on
        // this transport, and a document that spanned several would end it.
        if let Ok(value @ serde_json::Value::Object(_)) =
            serde_json::from_str::<serde_json::Value>(refusal.unwrap_or(&self.stdout).trim())
        {
            doc = doc.raw("structuredContent", &value.to_string());
        }
        if !self.stderr.trim().is_empty() {
            // Warnings live on stderr precisely so a caller's parser keeps
            // reading stdout (§4). Carried separately here for the same reason.
            doc = doc.str("stderr", self.stderr.trim());
        }
        doc.finish()
    }
}

/// Whether a line of stderr is the refusal document of ADR-4d9fb7375dc1: one
/// JSON object carrying an `error` object.
fn is_refusal(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line.trim())
        .is_ok_and(|v| v.get("error").is_some_and(serde_json::Value::is_object))
}

/// The argv for a call, from the table and the client's arguments.
///
/// `--repo` and `--json` are the server's, added here and never accepted from a
/// caller: the corpus is resolved from the identity a call named
/// ([`crate::corpora`]) and never written by hand into a flag, and the machine
/// document is the only shape this surface can describe.
///
/// **One `--repo`, and it names one corpus.** This is where the ban on a merged
/// claim space is mechanical rather than argued: whatever a server may reach,
/// what leaves it is one process addressed to one repository, exactly as a shell
/// would have addressed it.
pub fn argv(spec: &CommandSpec, repo: &Path, args: &Arguments) -> Vec<String> {
    let mut out = vec![spec.name.to_string()];
    out.extend(args.positionals.iter().cloned());
    for (name, values) in &args.flags {
        for value in values {
            out.push(format!("--{name}"));
            if !value.is_empty() {
                out.push(value.clone());
            }
        }
    }
    if !spec.refuses_globals.contains(&"--repo") {
        out.push("--repo".to_string());
        out.push(repo.display().to_string());
    }
    out.push("--json".to_string());
    out
}

/// A call's arguments, already validated against the table.
#[derive(Default)]
pub struct Arguments {
    pub positionals: Vec<String>,
    /// Flag name without dashes, and its values. A switch carries one empty
    /// string, which is what makes `argv` above emit the flag and no value.
    pub flags: Vec<(String, Vec<String>)>,
}

/// How long one call may run, and the sentence that states it.
///
/// **A session states its bound, and every call is held to it** (GitHub #877).
/// A call is a child process, and a session handles one message at a time, so a
/// child that never ends -- `watch` without `--once`, `edit` under an `EDITOR`
/// that waits for a window nobody will close -- used to be a session that never
/// answered again. Withholding those verbs was the issue's proposal and is what
/// ADR-fd98f4bc6dea forbids: the surface exposes every verb or none. So nothing
/// is withheld and everything is bounded.
///
/// **Long by default, because `done` is a call.** It runs the verifiers a task
/// declares, and this repository declares one with a twenty-minute timeout, so
/// a bound shorter than an hour would refuse a legitimate close.
/// `ANK_MCP_CALL_SECONDS` moves it, read once per session; a value that is not
/// a whole number of seconds above zero leaves the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound(pub u64);

impl Bound {
    pub const DEFAULT: Bound = Bound(3600);

    /// The bound this process runs under, from its environment.
    pub fn from_env() -> Bound {
        Bound::parse(
            std::env::var(ank_contract::env::ANK_MCP_CALL_SECONDS)
                .ok()
                .as_deref(),
        )
    }

    pub fn parse(value: Option<&str>) -> Bound {
        match value.and_then(|v| v.trim().parse::<u64>().ok()) {
            Some(n) if n > 0 => Bound(n),
            _ => Bound::DEFAULT,
        }
    }

    /// `3600 seconds`, `1 second`: the words the handshake and the refusal
    /// share, so a client can match one against the other.
    pub fn words(&self) -> String {
        match self.0 {
            1 => "1 second".to_string(),
            n => format!("{n} seconds"),
        }
    }

    fn duration(&self) -> Duration {
        Duration::from_secs(self.0)
    }

    /// The refusal a call that outran the bound is answered with.
    ///
    /// **Code 4, the call is not to be had** rather than 9: the environment is
    /// not broken and nothing needs repairing, the call simply cannot be served
    /// through this session. The message names the verb and the bound, and the
    /// hint names the two roads that do serve it.
    fn refusal(&self, verb: &str) -> Outcome {
        Outcome {
            code: ExitCode::Unavailable.code(),
            stdout: String::new(),
            stderr: ank_contract::json::refusal(
                ExitCode::Unavailable,
                &format!(
                    "ank {verb} did not answer within {}, the bound this session states, so it \
                     was ended with every process it started",
                    self.words()
                ),
                &[format!(
                    "run ank {verb} from a shell, where no session bounds it, or start the \
                     server with {} above the longest call it must serve",
                    ank_contract::env::ANK_MCP_CALL_SECONDS
                )],
                None,
            ),
        }
    }
}

/// Runs the verb in one corpus and returns what the process said.
///
/// The identity is the server's and is typed (§3, ADR-3877d2b7c0f5). One stdio
/// server serves one client, so one process is one caller: nothing here pools
/// several clients under a single identity, which ADR-fd98f4bc6dea forbids, and
/// nothing holds a claim on a client's behalf either. The claim a call takes is
/// the claim the CLI would have taken in that clone, on the same ref, arbitrated
/// by the same compare-and-swap.
///
/// **The corpus is an argument and the address is not.** A server may be able to
/// reach several (ADR-fd98f4bc6dea), and this function still sees exactly one --
/// which is why a claim taken through it is a claim in one clone and why no
/// arbitration across clones can be expressed here at all. The identity a call
/// writes under does not change with the corpus, and neither does the ref that
/// arbitrates it: one identity holding a lease in two corpora is two leases,
/// each on its own `refs/ank/*`, and that is the shape ADR-fd98f4bc6dea permits.
///
/// The working directory moves with the corpus. A relative path in an argument
/// is resolved by the process that receives it, so a call addressed to one
/// corpus and run from another would resolve `crates/**` against the wrong tree.
///
/// **Held to the session's bound** ([`Bound`]). The child is waited on by a
/// thread of its own and its two streams are drained by two more, so the wait
/// can end on the clock and a full pipe can never stall the child. Past the
/// bound the child is ended **with its whole tree**, not alone: `edit` runs its
/// editor through `sh`, and killing `ank` alone would leave the editor holding
/// the session's pipes and a window open on nothing.
pub fn run(
    spec: &CommandSpec,
    address: &Address,
    corpus: &Path,
    args: &Arguments,
) -> std::io::Result<Outcome> {
    run_within(spec, address, corpus, args, Bound::from_env())
}

/// [`run`], under a bound the caller already holds: the session's, read once
/// and stated in its handshake, so the bound a client was told is the bound
/// its calls meet.
pub fn run_within(
    spec: &CommandSpec,
    address: &Address,
    corpus: &Path,
    args: &Arguments,
    bound: Bound,
) -> std::io::Result<Outcome> {
    let mut cmd = Command::new(&address.exe);
    cmd.args(argv(spec, corpus, args))
        .env(ank_contract::env::ANK_AGENT, identity(&address.version))
        .current_dir(corpus)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // A group of its own on Unix, which is what lets the tree be ended in one
    // signal: everything the child starts joins it unless it leaves on purpose.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd.spawn()?;
    let pid = child.id();
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let (tx, waited) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait());
    });

    let status = match waited.recv_timeout(bound.duration()) {
        Ok(status) => status?,
        Err(_) => {
            end_tree(pid);
            // Reaped, so no zombie outlives the call; bounded anyway, because
            // a process that escaped the group must not hang the session the
            // bound exists to protect.
            let _ = waited.recv_timeout(GRACE);
            return Ok(bound.refusal(spec.name));
        }
    };
    Ok(Outcome {
        code: status.code().unwrap_or(1),
        stdout: stdout.recv_timeout(GRACE).unwrap_or_default(),
        stderr: stderr.recv_timeout(GRACE).unwrap_or_default(),
    })
}

/// How long the streams of a child that ended are waited for. They close the
/// moment the last holder exits, so this is only ever reached by a descendant
/// that left the group and kept a pipe; its bytes are then not the answer.
const GRACE: Duration = Duration::from_secs(5);

/// A stream read to its end on a thread of its own.
fn drain<R: Read + Send + 'static>(stream: Option<R>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        let _ = tx.send(String::from_utf8_lossy(&bytes).to_string());
    });
    rx
}

/// Ends a process and everything it started, given only its pid.
///
/// **Self-contained on purpose**: it reads nothing of a call or a session, so
/// whatever else has to end a tree -- `done`'s verifiers are the next
/// (TASK-35b2c8095410) -- can take it whole. Its one precondition is how the
/// process was spawned: on Unix it must lead its own process group
/// (`CommandExt::process_group(0)`), because the negative pid is what names
/// the tree; `taskkill /T` walks the tree by parentage and needs nothing.
///
/// **Through the system's own tool, and not a foreign call.** No decision here
/// bars one; what this avoids is spending a dependency (`libc` or a wrapper)
/// on a path taken only by a call that already outran its bound, when `kill`
/// and `taskkill` are on every machine this binary runs on. The cost is one
/// process, on that path alone. `crates/ank-mcp/tests/dependencies.rs` allows
/// exactly these two spawns, by name, in this function and nowhere else: ending
/// a tree runs no verb, so it is not the second dispatch path ADR-fd98f4bc6dea
/// forbids.
fn end_tree(pid: u32) {
    let mut cmd = match cfg!(windows) {
        true => {
            let mut c = Command::new("taskkill");
            c.args(["/T", "/F", "/PID", &pid.to_string()]);
            c
        }
        false => {
            let mut c = Command::new("kill");
            c.args(["-KILL", "--", &format!("-{pid}")]);
            c
        }
    };
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The typed identity this process writes under.
///
/// `$ANK_AGENT` from the environment wins, so a deployment that already names its
/// agents keeps naming them; otherwise the process names itself and its version,
/// which is the convention of §3 rather than a hostname.
///
/// **The name is the server's and the number is the binary's**
/// (TASK-ae64d1c5678d). `ank-mcp` is what wrote the record, which is what §3
/// asks a typed identity to say and is the same name `serverInfo` gives a
/// client. The version beside it is [`Address::version`] and not this crate's
/// `CARGO_PKG_VERSION`: a claim record outlives the session that took it, and a
/// reader who wants the build that wrote it needs a number `ank --version`
/// answers with -- one the release gates against the tag -- rather than the
/// number of a library nobody can install. `serverInfo` reads the same value, so
/// the two cannot disagree.
///
/// [`Address::version`]: crate::Address::version
pub fn identity(version: &str) -> String {
    std::env::var(ank_contract::env::ANK_AGENT)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| format!("ank-mcp/{version}"))
}
