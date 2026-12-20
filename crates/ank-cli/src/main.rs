//! The `ank` binary.
//!
//! Deliberately thin: it resolves the current directory, delegates to
//! [`cli::run`] and propagates the exit code. Nearly everything worth testing
//! lives in the modules, where it is testable without spawning a process — the
//! exception being what only exists once the process does, and the exit code
//! carrying the semantics of §4 is exactly that. `tests/cli.rs` spawns the real
//! binary for it.

// The foundation deliberately exposes more than dispatch consumes today:
// identity, config and store are written and tested here, but their callers
// are the verbs, which arrive task by task. The allow goes away with the last
// of them; keeping it at the root rather than scattered in annotations makes
// it visible and removable in one line.
#![allow(dead_code)]

mod cli;
mod config;
mod git;
mod identity;
mod init;
// The one writer and the one escaper, which now live in `ank-contract` so the
// protocol surface shares them rather than growing a second pair
// (TASK-e819448560e7). Re-exported under the path every call site already
// names: `crate::json::Obj` is what twenty-six documents are built with.
pub use ank_contract::json;
mod paint;
mod repo;
mod store;
mod style;

// Verb modules. Each is filled in by its own task — see .ank/tasks/ — and each
// adds its own arm to cli.rs::dispatch at that point; a verb whose module is
// still a stub answers not_implemented and names the task that owns it. They
// exist already so that the command table in cli.rs is complete and tested.
// `index` and `verify` are not verbs: nothing dispatches to them, the other
// modules call them.
mod archive;
mod claim;
mod commands;
mod context;
mod done;
mod edit;
mod editor;
mod entries;
mod graph;
mod hooks;
mod human;
mod index;
mod migrate;
mod skills;
mod status;
mod update;
mod verify;

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut out = std::io::stdout();
    // Detected here and nowhere else: this is the only place that knows what
    // the process was actually attached to, and answering the question once
    // keeps every verb downstream from asking it differently (§4).
    let style = style::detect();
    // `std::env::args` panics on an argument that is not Unicode and the
    // process exits 101, a code the table does not hold (GitHub #873). Read
    // the arguments as the OS hands them and refuse the first that is not.
    let argv = match unicode_args(std::env::args_os().skip(1).collect()) {
        Ok(argv) => argv,
        Err((err, json)) => {
            if json {
                eprintln!("{}", err.render_json());
            } else {
                eprintln!("{}", err.render_styled(style.on_stderr()));
            }
            std::process::exit(err.code.code());
        }
    };
    // The one bare integer in the tool, and it is where the type has to end:
    // `exit` takes an `i32` (§4, ADR-6fd69efb629c).
    std::process::exit(cli::run(&argv, &cwd, &mut out, style).code());
}

/// The arguments as strings, or the refusal of the first one that is not
/// Unicode, with whether the call asked for `--json` so the refusal is written
/// the way the caller reads it. One line either way: no hint, since no command
/// repairs an argument the shell built.
fn unicode_args(args: Vec<std::ffi::OsString>) -> Result<Vec<String>, (cli::CliError, bool)> {
    let json = args
        .iter()
        .take_while(|a| a.as_os_str() != "--")
        .any(|a| a == "--json" || a == "-j");
    let mut argv = Vec::with_capacity(args.len());
    for (n, arg) in args.into_iter().enumerate() {
        match arg.into_string() {
            Ok(s) => argv.push(s),
            Err(raw) => {
                let err = cli::CliError::new(
                    ank_contract::ExitCode::Generic,
                    format!(
                        "argument {} is not valid Unicode: '{}'",
                        n + 1,
                        raw.to_string_lossy()
                    ),
                );
                return Err((err, json));
            }
        }
    }
    Ok(argv)
}
