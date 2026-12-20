//! `ank hooks install claude` and `ank hooks remove claude`, through the binary
//! (ADR-67f7abf3657e, ADR-43cbb20dcbf1, TASK-f248037e8bab).
//!
//! The file is Claude Code's own `settings.json`, which its owner edits by hand
//! and other tools write into, so what is measured is bytes: every foreign byte
//! survives an install, a second install changes none, and a remove gives back
//! the file exactly as the first install found it. `CLAUDE_CONFIG_DIR` points
//! every run at a fixture, and `HOME` at an empty directory, so no run of this
//! suite can reach the settings of the machine it runs on.

use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ANK: &str = env!("CARGO_BIN_EXE_ank");

/// A settings file as its owner leaves it: keys ank has no business with, and
/// a hook of somebody else's on both events ank installs on.
const FOREIGN: &str = r#"{
  "model": "opus",
  "permissions": {
    "allow": ["Bash(git status)"]
  },
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          { "type": "command", "command": "herdr integration hook claude" }
        ]
      }
    ],
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          { "type": "command", "command": "moshi-hook pre" }
        ]
      }
    ],
    "Stop": [
      { "hooks": [ { "type": "command", "command": "moshi-hook stop" } ] }
    ]
  },
  "statusLine": { "type": "command", "command": "echo hi" }
}
"#;

struct Fixture {
    base: PathBuf,
}

impl Fixture {
    fn new() -> Fixture {
        let base = scratch::dir("hooks-install");
        fs::create_dir_all(base.join("config")).unwrap();
        fs::create_dir_all(base.join("home")).unwrap();
        fs::create_dir_all(base.join("cwd")).unwrap();
        Fixture { base }
    }

    fn config(&self) -> PathBuf {
        self.base.join("config")
    }

    fn settings(&self) -> PathBuf {
        self.config().join("settings.json")
    }

    fn ank(&self, args: &[&str]) -> Output {
        Command::new(ANK)
            .args(args)
            .current_dir(self.base.join("cwd"))
            .env("CLAUDE_CONFIG_DIR", self.config())
            .env("HOME", self.base.join("home"))
            .env("USERPROFILE", self.base.join("home"))
            .env("NO_COLOR", "1")
            .env("ANK_AGENT", "tool/1.0")
            .output()
            .expect("the binary must run")
    }

    fn read(&self) -> String {
        fs::read_to_string(self.settings()).expect("settings.json must exist")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn ok(out: &Output, what: &str) {
    assert!(
        out.status.success(),
        "{what}: exit {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn parse(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).unwrap_or_else(|e| panic!("not readable JSON: {e}\n{text}"))
}

/// The commands every entry of `event` runs, in the file's order.
fn commands(doc: &serde_yaml::Value, event: &str) -> Vec<String> {
    doc["hooks"][event]
        .as_sequence()
        .unwrap_or_else(|| panic!("hooks.{event} is not an array"))
        .iter()
        .flat_map(|entry| {
            entry["hooks"]
                .as_sequence()
                .expect("an entry carries a hooks array")
                .iter()
                .map(|h| h["command"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// What the entry for `event` runs: the installing binary, by absolute path,
/// in the form the harness's shell runs it.
fn ours(event: &str) -> String {
    format!("\"{}\" hooks run claude {event}", installed_binary())
}

/// The installing binary as an entry names it. On Windows that is not what
/// `fs::canonicalize` returns: the verbatim `\\?\` prefix is taken off and
/// the separators are forward slashes, because Claude Code runs the command
/// with Git Bash, which collapses `\\` inside double quotes and reads a
/// backslash as no separator at all. Spelled out here rather than borrowed
/// from the binary, so the expectation cannot share the binary's mistake.
pub(crate) fn installed_binary() -> String {
    let exe = fs::canonicalize(ANK).unwrap().display().to_string();
    if !cfg!(windows) {
        return exe;
    }
    let exe = match exe.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => exe.strip_prefix(r"\\?\").unwrap_or(&exe).to_string(),
    };
    assert!(!exe.starts_with(r"\\?"), "{exe}");
    exe.replace('\\', "/")
}

/// Whether `inner` is a subsequence of `outer`: every byte kept, in order.
fn kept(inner: &str, outer: &str) -> bool {
    let mut rest = outer.bytes();
    inner.bytes().all(|b| rest.any(|o| o == b))
}

fn files_under(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            found.push(path.display().to_string());
        }
    }
    found.sort();
    found
}

#[test]
fn install_adds_its_two_entries_and_every_foreign_byte_survives() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();

    let out = fx.ank(&["hooks", "install", "claude"]);
    ok(&out, "install");
    let after = fx.read();
    assert!(
        kept(FOREIGN, &after),
        "a foreign byte was lost or moved:\n{after}"
    );
    let doc = parse(&after);
    assert_eq!(
        commands(&doc, "SessionStart"),
        [
            "herdr integration hook claude".to_string(),
            ours("session-start")
        ]
    );
    assert_eq!(
        commands(&doc, "PreToolUse"),
        ["moshi-hook pre".to_string(), ours("pre-tool-use")]
    );
    assert_eq!(commands(&doc, "Stop"), ["moshi-hook stop"]);
    assert_eq!(doc["model"].as_str(), Some("opus"));
    assert_eq!(doc["statusLine"]["command"].as_str(), Some("echo hi"));
}

#[test]
fn a_second_install_leaves_the_file_byte_identical() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    let once = fx.read();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install, again");
    assert_eq!(fx.read(), once, "a second install moved a byte");
}

#[test]
fn remove_gives_back_the_file_as_the_first_install_found_it() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    ok(&fx.ank(&["hooks", "install", "claude"]), "install, again");
    ok(&fx.ank(&["hooks", "remove", "claude"]), "remove");
    assert_eq!(fx.read(), FOREIGN);
    // Nothing left to take out is not an error, and changes nothing either.
    ok(&fx.ank(&["hooks", "remove", "claude"]), "remove, again");
    assert_eq!(fx.read(), FOREIGN);
}

/// The shapes a hand-kept file takes that the pretty one above does not: an
/// event array that exists and is empty, a `hooks` object with neither event,
/// no `hooks` at all, an empty object, and all of it on one line.
#[test]
fn remove_restores_every_shape_install_had_to_create_into() {
    for before in [
        "{\n  \"hooks\": {\n    \"SessionStart\": [],\n    \"PreToolUse\": [ ]\n  }\n}\n",
        "{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n",
        "{\n  \"hooks\": {}\n}\n",
        "{\n  \"model\": \"opus\"\n}\n",
        "{}\n",
        "{}",
        "{\"model\":\"opus\",\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"x\"}]}]}}",
        "{\r\n\t\"model\": \"opus\"\r\n}\r\n",
    ] {
        let fx = Fixture::new();
        fs::write(fx.settings(), before).unwrap();
        ok(&fx.ank(&["hooks", "install", "claude"]), "install");
        let after = fx.read();
        assert!(kept(before, &after), "{before:?} lost a byte:\n{after}");
        let doc = parse(&after);
        assert_eq!(commands(&doc, "SessionStart"), [ours("session-start")], "{before:?}");
        assert_eq!(commands(&doc, "PreToolUse"), [ours("pre-tool-use")], "{before:?}");
        ok(&fx.ank(&["hooks", "install", "claude"]), "install, again");
        assert_eq!(fx.read(), after, "{before:?}: a second install moved a byte");
        ok(&fx.ank(&["hooks", "remove", "claude"]), "remove");
        assert_eq!(fx.read(), before, "remove did not restore {before:?}");
    }
}

#[test]
fn with_no_settings_install_creates_one_holding_only_its_entries() {
    let fx = Fixture::new();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    let doc = parse(&fx.read());
    let root = doc.as_mapping().expect("an object");
    assert_eq!(root.len(), 1, "only hooks: {doc:?}");
    let hooks = doc["hooks"].as_mapping().expect("hooks is an object");
    assert_eq!(hooks.len(), 2, "only its two events: {doc:?}");
    assert_eq!(commands(&doc, "SessionStart"), [ours("session-start")]);
    assert_eq!(commands(&doc, "PreToolUse"), [ours("pre-tool-use")]);
}

/// A directory that does not exist yet is created, since that is where Claude
/// Code would look; it is the settings file's directory and nothing beside it.
#[test]
fn no_file_other_than_settings_json_is_written() {
    let fx = Fixture::new();
    fs::remove_dir_all(fx.config()).unwrap();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    ok(&fx.ank(&["hooks", "install", "claude"]), "install, again");
    assert_eq!(
        files_under(&fx.base),
        [fx.settings().display().to_string()],
        "install wrote beside the settings file"
    );
    ok(&fx.ank(&["hooks", "remove", "claude"]), "remove");
    assert_eq!(files_under(&fx.base), [fx.settings().display().to_string()]);
}

/// Without `CLAUDE_CONFIG_DIR`, the file is `.claude/settings.json` in the home
/// directory, which is where Claude Code reads it.
#[test]
fn without_claude_config_dir_the_file_is_under_home() {
    let fx = Fixture::new();
    let out = Command::new(ANK)
        .args(["hooks", "install", "claude"])
        .current_dir(fx.base.join("cwd"))
        .env_remove("CLAUDE_CONFIG_DIR")
        .env("HOME", fx.base.join("home"))
        .env("USERPROFILE", fx.base.join("home"))
        .output()
        .unwrap();
    ok(&out, "install");
    let doc = parse(&fs::read_to_string(fx.base.join("home/.claude/settings.json")).unwrap());
    assert_eq!(commands(&doc, "SessionStart"), [ours("session-start")]);
}

#[test]
fn another_agent_is_refused_naming_claude_as_the_only_one() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();
    for verb in ["install", "remove"] {
        let out = fx.ank(&["hooks", verb, "codex"]);
        assert_ne!(out.status.code(), Some(0), "{verb} codex must be refused");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("codex") && said.contains("claude"),
            "the refusal names the agent and the only one there is: {said}"
        );
        assert_eq!(fx.read(), FOREIGN, "a refusal writes nothing");
    }
    let out = fx.ank(&["hooks", "install"]);
    assert_ne!(out.status.code(), Some(0), "an install names its agent");
    assert!(String::from_utf8_lossy(&out.stderr).contains("claude"));
}

#[test]
fn a_file_that_is_not_an_object_is_refused_and_left_alone() {
    for before in [
        "",
        "[]\n",
        "{\"hooks\": [] }\n",
        "{ \"model\": \n",
        "{\"hooks\":{\"SessionStart\":{}}}",
    ] {
        let fx = Fixture::new();
        fs::write(fx.settings(), before).unwrap();
        let out = fx.ank(&["hooks", "install", "claude"]);
        assert_ne!(out.status.code(), Some(0), "{before:?} must be refused");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("settings.json"),
            "the refusal names the file: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(fx.read(), before, "a refusal writes nothing");
    }
}

#[test]
fn help_lists_hooks_and_declares_it_writes_nothing_in_the_corpus() {
    let fx = Fixture::new();
    let out = fx.ank(&["help"]);
    ok(&out, "help");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("ank hooks <install|remove|run|status>"),
        "help lists hooks:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let out = fx.ank(&["help", "--json"]);
    ok(&out, "help --json");
    let doc = parse(&String::from_utf8_lossy(&out.stdout));
    let hooks = doc["verbs"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|v| v["name"].as_str() == Some("hooks"))
        .expect("help --json carries hooks");
    assert_eq!(hooks["writes"].as_str(), Some("nothing"));
}

/// The documents `install` and `remove` answer under `--json`, pinned, with the
/// fixture's path named away since it changes every run.
#[test]
fn json_golden_hooks() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();
    let settings = fx.settings().display().to_string();
    let escaped = settings.replace('\\', "\\\\");
    for (name, verb) in [
        ("hooks-install", "install"),
        ("hooks-install-again", "install"),
        ("hooks-remove", "remove"),
    ] {
        let out = fx.ank(&["hooks", verb, "claude", "--json"]);
        ok(&out, name);
        let text = String::from_utf8_lossy(&out.stdout).replace(&escaped, "<SETTINGS>");
        crate::fixture::pin(name, &text);
    }
}

/// `run` is what the entries call, and until its events are served it says
/// nothing and lets the call through: a hook that fails blocks the harness.
#[test]
fn run_is_silent_and_exits_zero() {
    let fx = Fixture::new();
    for event in ["session-start", "pre-tool-use", "no-such-event"] {
        let out = fx.ank(&["hooks", "run", "claude", event]);
        assert_eq!(out.status.code(), Some(0), "{event}");
        assert!(out.stdout.is_empty(), "{event}: run printed something");
    }
}

/// The matcher of the PreToolUse entry before shell calls were guarded, and
/// the one written since (ADR-ddbe024ca7f2): a Bash call reaches the hook only
/// when the entry is matched to it.
const OLD_MATCHER: &str = "\"Read|Write|Edit|MultiEdit|NotebookEdit|Glob|Grep\"";
const MATCHER: &str = "\"Read|Write|Edit|MultiEdit|NotebookEdit|Glob|Grep|Bash\"";

/// Every shape the install tests above write into, the foreign file among them.
fn shapes() -> Vec<&'static str> {
    vec![
        FOREIGN,
        "{\n  \"hooks\": {\n    \"SessionStart\": [],\n    \"PreToolUse\": [ ]\n  }\n}\n",
        "{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n",
        "{\n  \"hooks\": {}\n}\n",
        "{\n  \"model\": \"opus\"\n}\n",
        "{}\n",
        "{\"model\":\"opus\",\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"x\"}]}]}}",
        "{\r\n\t\"model\": \"opus\"\r\n}\r\n",
    ]
}

#[test]
fn the_pre_tool_use_entry_is_matched_to_shell_calls() {
    let fx = Fixture::new();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    let text = fx.read();
    assert!(text.contains(MATCHER), "{text}");
    let doc = parse(&text);
    assert_eq!(
        doc["hooks"]["PreToolUse"][0]["matcher"].as_str(),
        Some("Read|Write|Edit|MultiEdit|NotebookEdit|Glob|Grep|Bash")
    );
}

/// What an earlier install wrote, the entry matched to the file tools alone:
/// install moves its matcher and nothing else, a second install leaves the
/// file as the first left it, and remove from either takes out exactly what
/// install wrote (ADR-43cbb20dcbf1).
#[test]
fn an_entry_an_earlier_install_wrote_is_upgraded_in_place_and_removed_whole() {
    for before in shapes() {
        let fx = Fixture::new();
        fs::write(fx.settings(), before).unwrap();
        ok(&fx.ank(&["hooks", "install", "claude"]), "install");
        let current = fx.read();
        assert_eq!(current.matches(MATCHER).count(), 1, "{before:?}: {current}");
        let earlier = current.replace(MATCHER, OLD_MATCHER);

        // Removed whole, as the earlier binary would have removed it.
        fs::write(fx.settings(), &earlier).unwrap();
        ok(&fx.ank(&["hooks", "remove", "claude"]), "remove");
        assert_eq!(fx.read(), before, "remove left a byte of {before:?}");

        // Upgraded: the matcher moves, every other byte stays.
        fs::write(fx.settings(), &earlier).unwrap();
        let out = fx.ank(&["hooks", "install", "claude"]);
        ok(&out, "install over the earlier entry");
        assert_eq!(
            fx.read(),
            current,
            "{before:?}: the upgrade moved another byte"
        );
        ok(&fx.ank(&["hooks", "install", "claude"]), "install, again");
        assert_eq!(
            fx.read(),
            current,
            "{before:?}: a second install moved a byte"
        );
        ok(&fx.ank(&["hooks", "remove", "claude"]), "remove");
        assert_eq!(fx.read(), before, "{before:?}: remove after the upgrade");
    }
}

/// The entry install writes is a command the harness can run. Claude Code
/// hands it to a POSIX shell, Git Bash on Windows, so the test does the same:
/// `sh -c` with the command exactly as written into the settings, from a
/// directory outside any corpus, where `run` says nothing and exits 0. An exit
/// 127 is the shell failing to find the binary the entry names, which is what
/// every hook did on Windows while the path carried the `\\?\` prefix.
#[test]
fn the_installed_command_runs_through_the_shell_the_harness_uses() {
    let fx = Fixture::new();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    let doc = parse(&fx.read());
    for event in ["SessionStart", "PreToolUse"] {
        let [command] = commands(&doc, event)
            .try_into()
            .unwrap_or_else(|c| panic!("{event}: one entry, and the settings hold {c:?}"));
        let out = Command::new("sh")
            .arg("-c")
            .arg(&command)
            .current_dir(fx.base.join("cwd"))
            .env("CLAUDE_CONFIG_DIR", fx.config())
            .env("HOME", fx.base.join("home"))
            .env("USERPROFILE", fx.base.join("home"))
            .env("ANK_AGENT", "tool/1.0")
            .stdin(std::process::Stdio::null())
            .output()
            .expect("sh must run");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{event}: sh -c {command}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// The binary as ank 0.9.4 named it on Windows, read back from the settings
/// file of #854: the verbatim `\\?\` path `fs::canonicalize` returns, which
/// Git Bash cannot run. Written into JSON, so every backslash is doubled.
pub(crate) const VERBATIM: &str = r"\\?\C:\Users\me\AppData\Roaming\npm\node_modules\@haksolot\ank\node_modules\@haksolot\ank-win32-x64\bin\ank.exe";

/// `text` with every entry install wrote naming `binary` instead of the
/// installing one, as an earlier version of ank would have left it.
pub(crate) fn naming(text: &str, binary: &str) -> String {
    let quoted = |path: &str| format!("\\\"{}\\\"", path.replace('\\', "\\\\"));
    let ours = quoted(&installed_binary());
    assert_eq!(text.matches(&ours).count(), 2, "{text}");
    text.replace(&ours, &quoted(binary))
}

/// A settings file an earlier version wrote with the verbatim path (#854): a
/// second install replaces both entries with the form install writes today,
/// leaving the file byte for byte as a fresh install over the same foreign
/// entries leaves it, and no `\\?\` survives (TASK-abb48ad1c4c7).
#[test]
fn an_entry_naming_a_verbatim_path_is_replaced_by_the_form_install_writes() {
    let fx = Fixture::new();
    fs::write(fx.settings(), FOREIGN).unwrap();
    ok(&fx.ank(&["hooks", "install", "claude"]), "install");
    let fresh = fx.read();
    let verbatim = naming(&fresh, VERBATIM);
    assert!(verbatim.contains(r"\\\\?\\C:"), "{verbatim}");

    fs::write(fx.settings(), &verbatim).unwrap();
    ok(
        &fx.ank(&["hooks", "install", "claude"]),
        "install over 0.9.4",
    );
    let after = fx.read();
    assert_eq!(after, fresh, "the second install left another form");
    assert!(!after.contains('?'), "{after}");
    let doc = parse(&after);
    for (event, run) in [
        ("SessionStart", "session-start"),
        ("PreToolUse", "pre-tool-use"),
    ] {
        assert!(
            commands(&doc, event).contains(&ours(run)),
            "{event}: {after}"
        );
    }
}
