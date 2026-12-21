//! `update`: the one verb that asks whether a newer release exists
//! (ADR-35a57bfe4cde, §4).
//!
//! **Through the binary, against a bare repository standing in for the release
//! repository.** The criterion is a statement about a process: what it prints,
//! what it exits with, which processes it starts. `ANK_UPDATE_REPOSITORY` is the
//! seam that points the verb at the stand-in, and it is the seam a mirror uses
//! in production, which is why the verb's help names it.
//!
//! Process counts are read from `GIT_TRACE` at an absolute path and never from
//! a wall clock (CLAUDE.md): a process that did not start leaves no line, on
//! every platform, however loaded the runner is.

use crate::fixture;
use crate::scratch;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

const ANK: &str = env!("CARGO_BIN_EXE_ank");

/// The version the binary was built with, which is what `update` reports as
/// running and what `ank --version` prints first.
const RUNNING: &str = env!("CARGO_PKG_VERSION");

/// What git prefixes the argument list of every git it runs, under `GIT_TRACE`.
const MARK: &str = "trace: built-in: git ";

/// The route executables `update` could start and must not under `--check`.
const ROUTES: &[&str] = &[
    "npm",
    "npx",
    "sh",
    "curl",
    "powershell",
    "pwsh",
    "brew",
    "scoop",
];

/// git's global and system configuration for every process this suite spawns,
/// so a machine that signs commits by default cannot decide whether a fixture
/// commits.
fn isolated_git_config() -> &'static Path {
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        let p = scratch::path("update-it-gitconfig");
        fs::write(
            &p,
            "[commit]\n\tgpgsign = false\n[tag]\n\tgpgsign = false\n[user]\n\tname = t\n\temail = t@example.com\n",
        )
        .unwrap();
        p
    })
    .as_path()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", isolated_git_config())
        .env("GIT_CONFIG_SYSTEM", isolated_git_config())
        .output()
        .expect("git must be on PATH");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A bare repository holding one commit and every tag in `tags` pointing at it.
fn release_repository(what: &str, tags: &[&str]) -> PathBuf {
    let bare = scratch::dir(what);
    git(&bare, &["init", "--bare", "-q"]);
    let tree = git(&bare, &["hash-object", "-t", "tree", "-w", "--stdin"]);
    let commit = git(
        &bare,
        &["commit-tree", "--no-gpg-sign", "-m", "release", &tree],
    );
    for tag in tags {
        git(&bare, &["update-ref", &format!("refs/tags/{tag}"), &commit]);
    }
    bare
}

/// A directory of stub route executables.
///
/// Each one appends `start:<name>` and then `arg:<value>` per argument to
/// `$ANK_STUB_RECORD`, and exits `$ANK_STUB_CODE`. The POSIX stubs write their
/// lines to a file of their own and append it in one write: `curl` and `sh` run
/// at once, and line by line their records interleaved on macOS.
///
/// Two of them do what the
/// route they stand in for does to the directory, and only when that code is 0
/// and `$ANK_STUB_INSTALLED` names a file: the installer (`sh`, `powershell`)
/// first records whether the running executable is still where it was, as
/// `exists:yes` or `exists:no`, then writes the file into the directory it was
/// given; `npm`, `brew` and `scoop` write it over `$ANK_STUB_TARGET`, the path
/// the package manager owns.
///
/// The POSIX `sh` reads `--dir` out of its own arguments, which is the proof
/// that the flag carries the directory. `powershell` receives its script
/// encoded, so its stub is told the directory in `$ANK_STUB_DIR` instead and
/// the test decodes the script to check it.
fn stubs(what: &str) -> PathBuf {
    let dir = scratch::dir(what);
    for name in ROUTES {
        if cfg!(windows) {
            let rec = "\"%ANK_STUB_RECORD%\"";
            let mut script = format!("@echo off\r\n>> {rec} echo(start:{name}\r\n");
            if *name == "powershell" {
                script.push_str(&format!(
                    "if exist \"%ANK_STUB_DIR%\\ank.exe\" (>> {rec} echo(exists:yes) else (>> {rec} echo(exists:no)\r\n\
                     if \"%ANK_STUB_CODE%\"==\"0\" if defined ANK_STUB_INSTALLED copy /y \"%ANK_STUB_INSTALLED%\" \"%ANK_STUB_DIR%\\ank.exe\" >nul\r\n"
                ));
            }
            if ["npm", "brew", "scoop"].contains(name) {
                script.push_str(
                    "if \"%ANK_STUB_CODE%\"==\"0\" if defined ANK_STUB_INSTALLED copy /y \"%ANK_STUB_INSTALLED%\" \"%ANK_STUB_TARGET%\" >nul\r\n",
                );
            }
            script.push_str(&format!(
                ":loop\r\nif \"%~1\"==\"\" goto done\r\n>> {rec} echo(arg:%~1\r\nshift\r\ngoto loop\r\n:done\r\nexit /b %ANK_STUB_CODE%\r\n"
            ));
            fs::write(dir.join(format!("{name}.cmd")), script).unwrap();
        } else {
            let act = match *name {
                "sh" => {
                    "prev=; for a in \"$@\"; do [ \"$prev\" != --dir ] || d=$a; prev=$a; done\n\
                     if [ -e \"$d/ank\" ]; then echo exists:yes; else echo exists:no; fi >> \"$t\"\n\
                     if [ \"$ANK_STUB_CODE\" = 0 ] && [ -n \"${ANK_STUB_INSTALLED-}\" ]; then\n\
                     rm -f \"$d/ank\"; cp \"$ANK_STUB_INSTALLED\" \"$d/ank\"; chmod +x \"$d/ank\"; fi\n"
                }
                "npm" | "brew" | "scoop" => {
                    "if [ \"$ANK_STUB_CODE\" = 0 ] && [ -n \"${ANK_STUB_INSTALLED-}\" ]; then\n\
                     rm -f \"$ANK_STUB_TARGET\"; cp \"$ANK_STUB_INSTALLED\" \"$ANK_STUB_TARGET\"; chmod +x \"$ANK_STUB_TARGET\"; fi\n"
                }
                _ => "",
            };
            let path = dir.join(name);
            fs::write(
                &path,
                format!(
                    "#!/bin/sh\n\
                     t=\"$ANK_STUB_RECORD.$$\"\n\
                     {{ echo start:{name}; for a in \"$@\"; do printf 'arg:%s\\n' \"$a\"; done; }} > \"$t\"\n\
                     {act}\
                     cat \"$t\" >> \"$ANK_STUB_RECORD\"; rm -f \"$t\"\n\
                     exit \"${{ANK_STUB_CODE:-0}}\"\n"
                ),
            )
            .unwrap();
            make_executable(&path);
        }
    }
    dir
}

fn make_executable(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(_path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The stubs first on `PATH`, then whatever found git for this suite.
fn path_with(stubs: &Path) -> std::ffi::OsString {
    let mut dirs = vec![stubs.to_path_buf()];
    dirs.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(dirs).unwrap()
}

struct Run {
    out: Output,
    trace: String,
    record: Option<String>,
}

impl Run {
    fn code(&self) -> Option<i32> {
        self.out.status.code()
    }
    fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.out.stdout).to_string()
    }
    fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.out.stderr).to_string()
    }
    /// Every git command this run started, as its argument list.
    fn gits(&self) -> Vec<String> {
        self.trace
            .lines()
            .filter_map(|l| l.split_once(MARK).map(|(_, rest)| rest.to_string()))
            .collect()
    }
}

/// `ank <args>` from `dir`, with the route stubs on `PATH`, `GIT_TRACE` at an
/// absolute path, and the release repository named by the seam.
fn ank_in(dir: &Path, repository: &str, args: &[&str]) -> Run {
    ank_as(Path::new(ANK), dir, repository, args, &[])
}

/// The same run, of the executable at `exe` and with `env` added: the stubs
/// read what the test chose from there.
fn ank_as(
    exe: &Path,
    dir: &Path,
    repository: &str,
    args: &[&str],
    env: &[(&str, std::ffi::OsString)],
) -> Run {
    let bin = stubs("update-stubs");
    let record = scratch::dir("update-record").join("record");
    let trace = scratch::dir("update-trace").join("trace");
    let mut command = Command::new(exe);
    command
        .args(args)
        .current_dir(dir)
        .env("PATH", path_with(&bin))
        .env("ANK_STUB_RECORD", &record)
        .env("ANK_STUB_CODE", "0")
        .env("ANK_UPDATE_REPOSITORY", repository)
        .env("GIT_TRACE", &trace)
        .env("GIT_CONFIG_GLOBAL", isolated_git_config())
        .env("GIT_CONFIG_SYSTEM", isolated_git_config())
        .env("ANK_AGENT", "claude-code/update-it")
        .stdin(Stdio::null());
    for (key, value) in env {
        command.env(key, value);
    }
    // **A file this suite just wrote and made executable can be busy for a
    // moment**: another test thread's fork inherits the descriptor it was
    // written through until that child execs, and exec refuses a file open for
    // writing. The suite's race and not the verb's answer, so it is retried --
    // whether the busy file is the copy started here or a stub the verb starts.
    let mut attempts = 0;
    let out = loop {
        attempts += 1;
        let _ = fs::remove_file(&record);
        match command.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 20 => {}
            Err(e) => panic!("the binary must have been built: {e}"),
            Ok(out)
                if out.status.code() == Some(9)
                    && String::from_utf8_lossy(&out.stderr).contains("busy")
                    && attempts < 20 => {}
            Ok(out) => break out,
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    Run {
        out,
        trace: fs::read_to_string(&trace).unwrap_or_default(),
        record: fs::read_to_string(&record).ok(),
    }
}

fn check(repository: &Path, json: bool) -> Run {
    let empty = scratch::dir("update-cwd");
    let mut args = vec!["update", "--check"];
    if json {
        args.push("--json");
    }
    ank_in(&empty, &repository.to_string_lossy(), &args)
}

/// The latest release is the highest tag of the exact form vMAJOR.MINOR.PATCH,
/// compared per component as numbers, and every other tag is ignored however
/// high it reads.
const NEWER_TAGS: &[&str] = &[
    "v9000.9.0",
    "v9000.10.0",
    "v9999.0.0-rc.1",
    "v99999.0",
    "99999.0.0",
    "v99999.0.0.0",
    "latest",
    "release-99999.0.0",
];

#[test]
fn check_names_the_running_version_and_a_newer_release() {
    let bare = release_repository("update-newer", NEWER_TAGS);
    let run = check(&bare, false);
    assert_eq!(
        run.code(),
        Some(0),
        "a newer release is an answer, not a finding:\n{}{}",
        run.stdout(),
        run.stderr()
    );
    let stdout = run.stdout();
    let lines: Vec<&str> = stdout.lines().map(str::trim_end).collect();
    assert!(
        lines
            .iter()
            .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["running", RUNNING]),
        "the running version is not printed:\n{stdout}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["latest", "9000.10.0"]),
        "the latest release is not v9000.10.0:\n{stdout}"
    );
    assert!(
        stdout.contains("a newer release exists"),
        "it does not say a newer release exists:\n{stdout}"
    );
}

#[test]
fn check_says_up_to_date_when_the_running_version_is_the_latest() {
    let tag = format!("v{RUNNING}");
    let bare = release_repository("update-current", &["v0.0.1", &tag, "v99999.0.0-beta"]);
    let run = check(&bare, false);
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    let stdout = run.stdout();
    assert!(
        stdout
            .lines()
            .any(|l| l.split_whitespace().collect::<Vec<_>>() == ["latest", RUNNING]),
        "the latest release is not the running one:\n{stdout}"
    );
    assert!(stdout.contains("up to date"), "{stdout}");
    assert!(!stdout.contains("a newer release exists"), "{stdout}");
}

#[test]
fn check_json_carries_current_latest_and_newer() {
    let bare = release_repository("update-json-newer", NEWER_TAGS);
    let run = check(&bare, true);
    assert_eq!(run.code(), Some(0), "{}", run.stderr());
    let doc = document(&run);
    assert_eq!(doc["current"].as_str(), Some(RUNNING), "{doc:?}");
    assert_eq!(doc["latest"].as_str(), Some("9000.10.0"), "{doc:?}");
    assert_eq!(doc["newer"].as_bool(), Some(true), "{doc:?}");

    let tag = format!("v{RUNNING}");
    let bare = release_repository("update-json-current", &[&tag]);
    let run = check(&bare, true);
    assert_eq!(run.code(), Some(0), "{}", run.stderr());
    let doc = document(&run);
    assert_eq!(doc["current"].as_str(), Some(RUNNING), "{doc:?}");
    assert_eq!(doc["latest"].as_str(), Some(RUNNING), "{doc:?}");
    assert_eq!(doc["newer"].as_bool(), Some(false), "{doc:?}");
}

/// The `--json` document on stdout, which must be the only thing there.
fn document(run: &Run) -> serde_yaml::Value {
    let stdout = run.stdout();
    assert_eq!(
        stdout.trim().lines().count(),
        1,
        "--json printed more than one document:\n{stdout}"
    );
    serde_yaml::from_str(&stdout).unwrap_or_else(|e| panic!("not a document ({e}):\n{stdout}"))
}

/// **It starts no process but git**, and of git exactly one ls-remote: the
/// route stubs record nothing, and the trace names no other git ank started.
/// `upload-pack` is the far end of a local ls-remote, started by git.
#[test]
fn check_starts_one_git_ls_remote_and_nothing_else() {
    let bare = release_repository("update-processes", NEWER_TAGS);
    let run = check(&bare, false);
    assert_eq!(run.code(), Some(0), "{}", run.stderr());
    assert_eq!(
        run.record, None,
        "--check started a route executable, which installs"
    );
    let gits = run.gits();
    let started: Vec<&String> = gits
        .iter()
        .filter(|g| !g.starts_with("upload-pack"))
        .collect();
    assert_eq!(
        started.len(),
        1,
        "ank started other git processes than one ls-remote: {gits:#?}"
    );
    assert!(
        started[0].starts_with("ls-remote --tags --refs "),
        "the one git is not ls-remote --tags --refs: {gits:#?}"
    );
    assert!(
        started[0].contains(&*bare.to_string_lossy()),
        "ls-remote did not ask the repository it was pointed at: {gits:#?}"
    );
}

#[test]
fn an_unreachable_repository_exits_9_naming_it() {
    let missing = scratch::path("update-no-such-repository");
    let run = check(&missing, false);
    assert_eq!(run.code(), Some(9), "{}{}", run.stdout(), run.stderr());
    assert!(
        run.stderr().contains(&*missing.to_string_lossy()),
        "the refusal does not name the repository it asked:\n{}",
        run.stderr()
    );
    assert_eq!(run.record, None);
}

/// **No other verb starts git ls-remote.** Counted over a run of `status` and
/// one of `context` in a corpus whose origin is a reachable repository holding
/// releases, so a verb that wanted to ask could have.
#[test]
fn status_and_context_start_no_ls_remote() {
    let bare = release_repository("update-origin", NEWER_TAGS);
    let tree = scratch::dir("update-corpus");
    git(&tree, &["init", "-q"]);
    git(&tree, &["commit", "-q", "--allow-empty", "-m", "root"]);
    git(&tree, &["remote", "add", "origin", &bare.to_string_lossy()]);
    let init = ank_in(&tree, &bare.to_string_lossy(), &["init"]);
    assert_eq!(init.code(), Some(0), "{}{}", init.stdout(), init.stderr());

    for verb in ["status", "context"] {
        let run = ank_in(&tree, &bare.to_string_lossy(), &[verb]);
        assert_eq!(run.code(), Some(0), "{verb}: {}", run.stderr());
        let mut gits = run.gits();
        if gits.is_empty() {
            // A warm `context` reads the refs from the files and its
            // directories from the cache, and may start no git at all
            // (TASK-b0f279b3de88). With the cache off it asks where the
            // repository is, so the trace is shown to be on.
            let ceiling = scratch::dir("update-no-ceiling").into_os_string();
            let run = ank_as(
                Path::new(ANK),
                &tree,
                &bare.to_string_lossy(),
                &[verb],
                &[("GIT_CEILING_DIRECTORIES", ceiling)],
            );
            assert_eq!(run.code(), Some(0), "{verb}: {}", run.stderr());
            gits = run.gits();
        }
        assert!(
            !gits.is_empty(),
            "{verb} left no trace, so the count below would prove nothing"
        );
        let asked: Vec<&String> = gits.iter().filter(|g| g.starts_with("ls-remote")).collect();
        assert!(asked.is_empty(), "{verb} started git ls-remote: {asked:#?}");
        assert_eq!(run.record, None, "{verb} started a route executable");
    }
}

/// The seam is named where a caller reads the verb: a mirror is a real use.
#[test]
fn help_names_the_flags_and_the_repository_seam() {
    let out = Command::new(ANK)
        .args(["help", "update"])
        .output()
        .expect("the binary must have been built");
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for needle in ["--check", "--version", "ANK_UPDATE_REPOSITORY"] {
        assert!(
            text.contains(needle),
            "help update does not name {needle}:\n{text}"
        );
    }
}

/// **The document is pinned by a golden** (ADR-6fd69efb629c), captured from the
/// process. The running version is masked as what the test knows is volatile:
/// it moves at every release and the shape does not, and the test
/// knows the value because the build told it.
#[test]
fn the_check_document_is_pinned_by_a_golden() {
    let bare = release_repository("update-golden", NEWER_TAGS);
    let run = check(&bare, true);
    assert_eq!(run.code(), Some(0), "{}", run.stderr());
    let masked = run.stdout().replace(
        &format!("\"current\":\"{RUNNING}\""),
        "\"current\":\"<VERSION>\"",
    );
    assert_ne!(
        masked,
        run.stdout(),
        "the running version was not in the document"
    );
    fixture::pin("update-check", &masked);
}

// ---------------------------------------------------------------------------
// Installing, through the route that placed the binary (TASK-1c8c100554a1)
// ---------------------------------------------------------------------------

/// The executable's file name on this platform.
const EXE: &str = if cfg!(windows) { "ank.exe" } else { "ank" };

/// The raw URL an installer is fetched from at `git_ref`: the tag of the
/// release it installs, or `main` for a release older than the tagged route
/// (TASK-1ea826115f7a, GitHub #789).
fn install_sh_at(git_ref: &str) -> String {
    format!("https://raw.githubusercontent.com/haksolot/ank/{git_ref}/install.sh")
}

fn install_ps1_at(git_ref: &str) -> String {
    format!("https://raw.githubusercontent.com/haksolot/ank/{git_ref}/install.ps1")
}

/// The installer URL a run handed its route: the second argument of `curl`, or
/// the `irm` argument inside the script PowerShell was handed.
fn fetched_installer(run: &Run) -> String {
    let calls = invocations(&run.record);
    if cfg!(windows) {
        let script = decoded_command(&args_of(&calls[0].1));
        script
            .split_once("irm ")
            .and_then(|(_, rest)| rest.split(')').next().map(str::to_string))
            .unwrap_or_else(|| panic!("no irm in: {script}"))
    } else {
        let curl = &calls
            .iter()
            .find(|(n, _)| n == "curl")
            .unwrap_or_else(|| panic!("no curl started: {:?}", run.record))
            .1;
        args_of(curl)[1].clone()
    }
}

/// A copy of the built binary at `rel` under a fresh directory, which is where
/// the route under test would have placed it. A copy and never a link: the
/// running executable is resolved from the process, and a link would resolve
/// back into the cargo target directory this suite refuses.
fn placed(what: &str, rel: &str) -> PathBuf {
    let exe = scratch::dir(what).join(rel).join(EXE);
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(ANK, &exe).expect("the built binary must be copyable");
    make_executable(&exe);
    exe
}

/// Where the npm package puts the platform binary on a global install: the
/// platform package nested inside `@haksolot/ank`'s own `node_modules`.
fn npm_placed(what: &str) -> PathBuf {
    let platform = if cfg!(windows) {
        "ank-win32-x64"
    } else if cfg!(target_os = "macos") {
        "ank-darwin-arm64"
    } else {
        "ank-linux-x64-musl"
    };
    placed(
        what,
        &format!("lib/node_modules/@haksolot/ank/node_modules/@haksolot/{platform}/bin"),
    )
}

/// Each invocation the stubs recorded, in order, as its name and its lines.
fn invocations(record: &Option<String>) -> Vec<(String, Vec<String>)> {
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for line in record.as_deref().unwrap_or_default().lines() {
        let line = line.trim_end();
        if let Some(name) = line.strip_prefix("start:") {
            all.push((name.to_string(), Vec::new()));
        } else if let Some((_, lines)) = all.last_mut() {
            lines.push(line.to_string());
        }
    }
    all
}

fn args_of(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| l.strip_prefix("arg:").map(str::to_string))
        .collect()
}

fn install(
    exe: &Path,
    repository: &Path,
    args: &[&str],
    env: &[(&str, std::ffi::OsString)],
) -> Run {
    let cwd = scratch::dir("update-install-cwd");
    let mut argv = vec!["update"];
    argv.extend_from_slice(args);
    ank_as(exe, &cwd, &repository.to_string_lossy(), &argv, env)
}

fn os(s: impl AsRef<std::ffi::OsStr>) -> std::ffi::OsString {
    s.as_ref().to_os_string()
}

/// The script a `powershell -EncodedCommand` was handed, decoded: base64 of
/// UTF-16LE, which is what PowerShell reads there.
fn decoded_command(args: &[String]) -> String {
    let at = args
        .iter()
        .position(|a| a == "-EncodedCommand")
        .unwrap_or_else(|| panic!("powershell was not handed -EncodedCommand: {args:?}"));
    let text = &args[at + 1];
    let mut bits = 0u32;
    let mut count = 0;
    let mut bytes = Vec::new();
    for c in text.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("not base64: {text}"),
        } as u32;
        bits = (bits << 6) | v;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|p| u16::from_le_bytes([p[0], *p.get(1).unwrap_or(&0)]))
        .collect();
    String::from_utf16(&units).expect("UTF-16LE")
}

/// **Any binary no npm tree holds runs the official installer for its
/// platform**, with the version, the directory of the running executable and
/// `--no-welcome`, and `update` exits with the installer's code.
#[test]
fn a_released_binary_runs_the_installer_and_exits_with_its_code() {
    let bare = release_repository("update-installer", NEWER_TAGS);
    let exe = placed("update-installer-bin", "bin");
    let dir = exe.parent().unwrap().to_path_buf();
    let run = install(
        &exe,
        &bare,
        &[],
        &[("ANK_STUB_CODE", os("42")), ("ANK_STUB_DIR", os(&dir))],
    );
    assert_eq!(
        run.code(),
        Some(42),
        "update exits with the route's code:\n{}{}",
        run.stdout(),
        run.stderr()
    );
    let calls = invocations(&run.record);
    if cfg!(windows) {
        let names: Vec<&str> = calls.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["powershell"], "{:?}", run.record);
        let script = decoded_command(&args_of(&calls[0].1));
        for needle in [
            install_ps1_at("v9000.10.0").as_str(),
            "-Version v9000.10.0",
            "-NoWelcome",
        ] {
            assert!(script.contains(needle), "{needle} is not in: {script}");
        }
        let given = script
            .split_once("-Dir '")
            .and_then(|(_, rest)| rest.split_once("' "))
            .map(|(d, _)| d.replace("''", "'"))
            .unwrap_or_else(|| panic!("no -Dir in: {script}"));
        assert_same_directory(&given, &dir);
    } else {
        let names: Vec<&str> = calls.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names.len(), 2, "{:?}", run.record);
        assert!(
            names.contains(&"curl") && names.contains(&"sh"),
            "{names:?}"
        );
        let curl = &calls.iter().find(|(n, _)| n == "curl").unwrap().1;
        assert_eq!(
            args_of(curl),
            ["-fsSL", install_sh_at("v9000.10.0").as_str()]
        );
        let sh = &calls.iter().find(|(n, _)| n == "sh").unwrap().1;
        let args = args_of(sh);
        assert_eq!(args.len(), 7, "{args:?}");
        assert_eq!(args[..5], ["-s", "--", "--version", "v9000.10.0", "--dir"]);
        assert_eq!(args[6], "--no-welcome");
        assert_same_directory(&args[5], &dir);
    }
}

/// **The installer is the one of the release it installs**: fetched at the tag
/// `v<version>`, so a commit to `main` reaches nobody's `update` before it is
/// released. A release at or below 0.9.4 predates that, and its tagged script
/// may not take the flags `update` passes, so it is fetched from `main` as
/// before (GitHub #789).
#[test]
fn the_installer_is_fetched_at_the_tag_it_installs_and_from_main_before_that() {
    for (version, git_ref) in [
        ("9000.10.0", "v9000.10.0"),
        ("0.9.5", "v0.9.5"),
        ("v0.10.0", "v0.10.0"),
        ("0.9.4", "main"),
        ("0.1.0", "main"),
    ] {
        let bare = release_repository("update-tagged", NEWER_TAGS);
        let exe = placed("update-tagged-bin", "bin");
        let dir = exe.parent().unwrap().to_path_buf();
        let run = install(
            &exe,
            &bare,
            &["--version", version],
            &[("ANK_STUB_CODE", os("3")), ("ANK_STUB_DIR", os(&dir))],
        );
        assert_eq!(
            run.code(),
            Some(3),
            "{version}: {}{}",
            run.stdout(),
            run.stderr()
        );
        let wanted = if cfg!(windows) {
            install_ps1_at(git_ref)
        } else {
            install_sh_at(git_ref)
        };
        assert_eq!(fetched_installer(&run), wanted, "--version {version}");
        assert!(
            run.stdout().contains(&wanted),
            "--version {version}: the line naming the route does not name {wanted}:\n{}",
            run.stdout()
        );
    }
}

/// The directory a route was handed is the one the executable was placed in,
/// compared as the filesystem resolves both: the running executable is
/// reported by the platform, which may spell a temporary directory otherwise
/// than the environment did (`/private/var` on macOS, a short name on Windows).
fn assert_same_directory(given: &str, placed: &Path) {
    let resolve = |p: &Path| fs::canonicalize(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    assert_eq!(
        resolve(Path::new(given)),
        resolve(placed),
        "the route was handed {given}, and the executable is in {}",
        placed.display()
    );
}

/// Where `brew install haksolot/ank/ank` puts the binary: the versioned keg
/// under a Homebrew prefix's `Cellar`. The prefix is the scratch directory, as
/// `/opt/homebrew` or `/home/linuxbrew/.linuxbrew` would be.
fn brew_placed(what: &str) -> PathBuf {
    placed(what, "Cellar/ank/0.0.1/bin")
}

/// The path that names the formula's current keg, `<prefix>/opt/ank`, which is
/// where the binary `brew upgrade` installed is found again.
fn brew_current(exe: &Path) -> PathBuf {
    let prefix = exe.ancestors().nth(5).unwrap();
    prefix.join("opt/ank/bin").join(EXE)
}

/// Where `scoop install ank` puts the binary: a version directory under the
/// apps directory of a Scoop root.
fn scoop_placed(what: &str) -> PathBuf {
    placed(what, "scoop/apps/ank/0.0.1")
}

/// `<root>/apps/ank/current`, the junction Scoop points at the version it
/// installed last.
fn scoop_current(exe: &Path) -> PathBuf {
    exe.parent().unwrap().with_file_name("current").join(EXE)
}

/// Where a Nix profile's `ank` resolves to: a store path. The store is a
/// directory the test owns, as `/nix/store` is for a real one.
fn nix_placed(what: &str) -> PathBuf {
    placed(
        what,
        "nix/store/0123456789abcdfghijklmnpqrsvwxyz-ank-0.0.1/bin",
    )
}

/// The one invocation a package-manager route must have started, and nothing
/// else: no installer, no npm, no second call.
fn assert_started_exactly(run: &Run, name: &str, args: &[&str]) {
    let calls = invocations(&run.record);
    let seen: Vec<(String, Vec<String>)> = calls
        .iter()
        .map(|(n, lines)| (n.clone(), args_of(lines)))
        .collect();
    let wanted = vec![(
        name.to_string(),
        args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
    )];
    assert_eq!(
        seen,
        wanted,
        "the route started something else than {name} {args:?} once:\n{}{}",
        run.stdout(),
        run.stderr()
    );
}

/// **A binary under a Homebrew prefix runs `brew upgrade haksolot/ank/ank`**,
/// once and nothing else, and the binary it then asks its version is the one
/// the formula's `opt` link names: the keg it ran from is the old version's.
#[test]
fn a_binary_under_a_homebrew_prefix_runs_brew_upgrade_once() {
    let bare = release_repository("update-brew", NEWER_TAGS);
    let exe = brew_placed("update-brew-bin");
    let current = brew_current(&exe);
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    let run = install(
        &exe,
        &bare,
        &[],
        &[
            ("ANK_STUB_INSTALLED", os(ANK)),
            ("ANK_STUB_TARGET", os(&current)),
        ],
    );
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    assert_started_exactly(&run, "brew", &["upgrade", "haksolot/ank/ank"]);
    assert!(
        run.stdout().contains("brew upgrade haksolot/ank/ank"),
        "the line naming the route does not name brew:\n{}",
        run.stdout()
    );
    assert!(exe.is_file(), "the old keg's binary was moved");
}

/// **brew exits with its own code, and `update` with it.**
#[test]
fn a_failing_brew_is_the_update_failing_with_its_code() {
    let bare = release_repository("update-brew-fails", NEWER_TAGS);
    let exe = brew_placed("update-brew-fails-bin");
    let run = install(&exe, &bare, &[], &[("ANK_STUB_CODE", os("42"))]);
    assert_eq!(run.code(), Some(42), "{}{}", run.stdout(), run.stderr());
    assert_started_exactly(&run, "brew", &["upgrade", "haksolot/ank/ank"]);
}

/// **A binary under a Scoop apps directory runs `scoop update ank`**, once and
/// nothing else, and the binary it then asks is the one `current` names.
#[test]
fn a_binary_under_a_scoop_apps_directory_runs_scoop_update_once() {
    let bare = release_repository("update-scoop", NEWER_TAGS);
    let exe = scoop_placed("update-scoop-bin");
    let current = scoop_current(&exe);
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    let run = install(
        &exe,
        &bare,
        &[],
        &[
            ("ANK_STUB_INSTALLED", os(ANK)),
            ("ANK_STUB_TARGET", os(&current)),
        ],
    );
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    assert_started_exactly(&run, "scoop", &["update", "ank"]);
    assert!(
        run.stdout().contains("scoop update ank"),
        "the line naming the route does not name scoop:\n{}",
        run.stdout()
    );
    assert!(exe.is_file(), "the old version's binary was moved");
}

/// **A package manager installs the release its formula or manifest carries**,
/// and takes no version: `--version` on those routes is refused before
/// anything starts, naming the command that upgrades.
#[test]
fn a_named_version_is_refused_where_a_package_manager_placed_the_binary() {
    let bare = release_repository("update-pm-version", NEWER_TAGS);
    for (exe, command) in [
        (
            brew_placed("update-pm-version-brew"),
            "brew upgrade haksolot/ank/ank",
        ),
        (scoop_placed("update-pm-version-scoop"), "scoop update ank"),
    ] {
        let run = install(&exe, &bare, &["--version", "0.0.1"], &[]);
        assert_eq!(run.code(), Some(1), "{}{}", run.stdout(), run.stderr());
        assert_eq!(run.record, None, "{command}: a route started");
        assert!(run.stderr().contains(command), "{}", run.stderr());
    }
}

/// **A binary in the Nix store installs nothing**: the store is immutable, so
/// it starts no route, exits 7 as the contract refuses a missing prerequisite,
/// and names the nix command that does the work.
#[test]
fn a_binary_in_the_nix_store_installs_nothing_and_names_nix() {
    let bare = release_repository("update-nix", NEWER_TAGS);
    let exe = nix_placed("update-nix-bin");
    let run = install(&exe, &bare, &[], &[]);
    assert_eq!(run.code(), Some(7), "{}{}", run.stdout(), run.stderr());
    assert_eq!(run.record, None, "a route started under the Nix store");
    let stderr = run.stderr();
    assert!(stderr.contains("Nix store"), "{stderr}");
    assert!(
        stderr.contains("nix profile upgrade ank"),
        "the refusal does not name the nix command:\n{stderr}"
    );
    assert!(exe.is_file());
}

/// **A binary inside the npm package installs nothing**: npm no longer carries
/// ank, so it starts no route, not even npm, exits 7, and names every route
/// that does carry it and the command that removes the npm install.
#[test]
fn a_binary_inside_the_npm_package_installs_nothing_and_names_the_routes() {
    let bare = release_repository("update-npm", NEWER_TAGS);
    let exe = npm_placed("update-npm-bin");
    let run = install(&exe, &bare, &[], &[]);
    assert_eq!(run.code(), Some(7), "{}{}", run.stdout(), run.stderr());
    assert_eq!(run.record, None, "a route started inside the npm package");
    let stderr = run.stderr();
    for needle in [
        "npm no longer carries ank",
        "curl -fsSL https://raw.githubusercontent.com/haksolot/ank/main/install.sh | sh",
        "irm https://raw.githubusercontent.com/haksolot/ank/main/install.ps1 | iex",
        "brew tap haksolot/ank https://github.com/haksolot/ank",
        "brew install haksolot/ank/ank",
        "scoop bucket add ank https://github.com/haksolot/ank",
        "scoop install ank",
        "nix profile install github:haksolot/ank",
        "npm uninstall -g @haksolot/ank",
    ] {
        assert!(
            stderr.contains(needle),
            "the refusal does not name {needle}:\n{stderr}"
        );
    }
    assert!(exe.is_file());
}

/// **`--check` installs nothing on any route**: it answers, exits 0 and starts
/// no route executable, wherever the binary was placed.
#[test]
fn check_installs_nothing_on_every_route() {
    let bare = release_repository("update-check-routes", NEWER_TAGS);
    for exe in [
        placed("update-check-routes-installer", "bin"),
        brew_placed("update-check-routes-brew"),
        scoop_placed("update-check-routes-scoop"),
        nix_placed("update-check-routes-nix"),
        npm_placed("update-check-routes-npm"),
    ] {
        let run = install(&exe, &bare, &["--check"], &[]);
        assert_eq!(
            run.code(),
            Some(0),
            "{}: {}{}",
            exe.display(),
            run.stdout(),
            run.stderr()
        );
        assert!(
            run.stdout().contains("a newer release exists"),
            "{}",
            run.stdout()
        );
        assert_eq!(
            run.record,
            None,
            "{}: --check started a route",
            exe.display()
        );
    }
}

/// **At or above the latest release, nothing is installed** and no route
/// starts; `--version` installs what it names, older included.
#[test]
fn an_up_to_date_binary_installs_nothing_unless_a_version_is_named() {
    let tag = format!("v{RUNNING}");
    for tags in [vec![tag.as_str()], vec!["v0.0.1"]] {
        let bare = release_repository("update-uptodate", &tags);
        let exe = placed("update-uptodate-bin", "bin");
        let run = install(&exe, &bare, &[], &[]);
        assert_eq!(
            run.code(),
            Some(0),
            "{tags:?}: {}{}",
            run.stdout(),
            run.stderr()
        );
        assert!(
            run.stdout().contains("up to date"),
            "{tags:?}: {}",
            run.stdout()
        );
        assert_eq!(run.record, None, "{tags:?}: a route started");
    }

    let bare = release_repository("update-older", &[&tag]);
    let exe = placed("update-older-bin", "bin");
    let dir = exe.parent().unwrap().to_path_buf();
    let run = install(
        &exe,
        &bare,
        &["--version", "0.0.1"],
        &[("ANK_STUB_CODE", os("3")), ("ANK_STUB_DIR", os(&dir))],
    );
    assert_eq!(run.code(), Some(3), "{}{}", run.stdout(), run.stderr());
    let record = run.record.clone().unwrap_or_default();
    let wanted = if cfg!(windows) {
        let calls = invocations(&run.record);
        decoded_command(&args_of(&calls[0].1))
    } else {
        record.clone()
    };
    assert!(
        wanted.contains("v0.0.1"),
        "--version 0.0.1 did not reach the route: {wanted}"
    );
}

/// **A binary under a cargo target directory is refused at 7**, naming cargo
/// build, and starts no route. The suite's own binary is exactly that.
#[test]
fn a_binary_under_a_cargo_target_directory_is_refused() {
    let bare = release_repository("update-cargo", NEWER_TAGS);
    let cwd = scratch::dir("update-cargo-cwd");
    let run = ank_in(&cwd, &bare.to_string_lossy(), &["update"]);
    assert_eq!(run.code(), Some(7), "{}{}", run.stdout(), run.stderr());
    assert!(run.stderr().contains("cargo build"), "{}", run.stderr());
    assert_eq!(run.record, None, "a route started");
}

/// **On Windows the running executable is out of the way before the installer
/// starts**; elsewhere it stays where it is until the installer replaces it.
#[test]
fn the_running_executable_is_renamed_aside_on_windows_only() {
    let bare = release_repository("update-aside", NEWER_TAGS);
    let exe = placed("update-aside-bin", "bin");
    let dir = exe.parent().unwrap().to_path_buf();
    let run = install(
        &exe,
        &bare,
        &[],
        &[
            ("ANK_STUB_CODE", os("0")),
            ("ANK_STUB_DIR", os(&dir)),
            ("ANK_STUB_INSTALLED", os(ANK)),
        ],
    );
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    let record = run.record.clone().unwrap_or_default();
    let expected = if cfg!(windows) {
        "exists:no"
    } else {
        "exists:yes"
    };
    assert!(
        record.lines().any(|l| l.trim_end() == expected),
        "the installer did not find {expected}:\n{record}"
    );
    assert!(
        exe.is_file(),
        "nothing is at {} after the install",
        exe.display()
    );
}

/// **A failed install on Windows puts the running executable back**, so a
/// route that wrote nothing leaves the binary where it was.
#[test]
fn a_failed_install_leaves_the_binary_where_it_was() {
    let bare = release_repository("update-failed", NEWER_TAGS);
    let exe = placed("update-failed-bin", "bin");
    let dir = exe.parent().unwrap().to_path_buf();
    let run = install(
        &exe,
        &bare,
        &[],
        &[("ANK_STUB_CODE", os("4")), ("ANK_STUB_DIR", os(&dir))],
    );
    assert_eq!(run.code(), Some(4), "{}{}", run.stdout(), run.stderr());
    assert!(exe.is_file(), "the binary is gone from {}", exe.display());
}

/// **After the route exits 0, the installed binary is asked its version**, and
/// the same skill revision says nothing about the skills.
#[test]
fn the_same_skill_revision_names_nothing_after_the_install() {
    let bare = release_repository("update-same-skills", NEWER_TAGS);
    let exe = brew_placed("update-same-skills-bin");
    let current = brew_current(&exe);
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    let run = install(
        &exe,
        &bare,
        &[],
        &[
            ("ANK_STUB_INSTALLED", os(ANK)),
            ("ANK_STUB_TARGET", os(&current)),
        ],
    );
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    let said = format!("{}{}", run.stdout(), run.stderr());
    assert!(!said.contains("skills --install"), "{said}");
    assert!(
        invocations(&run.record).iter().all(|(n, _)| n != "npx"),
        "update ran npx: {:?}",
        run.record
    );
}

/// **Another skill revision in the installed binary is named in one line**, and
/// `ank skills --install` is never run: no npx starts. The installed binary is
/// a script answering `--version` for another build, which is why this one is
/// POSIX only; Windows runs the same-revision case above.
#[cfg(unix)]
#[test]
fn another_skill_revision_names_skills_install_and_never_runs_it() {
    let bare = release_repository("update-other-skills", NEWER_TAGS);
    let exe = placed("update-other-skills-bin", "bin");
    let other = scratch::dir("update-other-skills-build").join("ank");
    fs::write(
        &other,
        "#!/bin/sh\necho 'ank 9000.10.0 (0123456789ab, skill fedcba987654)'\n",
    )
    .unwrap();
    make_executable(&other);
    let run = install(&exe, &bare, &[], &[("ANK_STUB_INSTALLED", os(&other))]);
    assert_eq!(run.code(), Some(0), "{}{}", run.stdout(), run.stderr());
    let said = format!("{}{}", run.stdout(), run.stderr());
    let lines: Vec<&str> = said
        .lines()
        .filter(|l| l.contains("ank skills --install"))
        .collect();
    assert_eq!(
        lines.len(),
        1,
        "one line names ank skills --install:\n{said}"
    );
    assert!(
        invocations(&run.record).iter().all(|(n, _)| n != "npx"),
        "update ran npx: {:?}",
        run.record
    );
}

// ---------------------------------------------------------------------------
// A route that exits 0 and leaves nothing that runs (TASK-0766190c03bf)
// ---------------------------------------------------------------------------

/// **A package manager exiting 0 with no binary where it installs one is a
/// failure**, at 9, naming the path and the command that repairs it. The stub
/// is handed a file that does not exist to install, so it writes nothing at the
/// formula's `opt` path, which is what npm did on 2026-10-13 when it resolved
/// the platform package from a stale packument and skipped it.
#[test]
fn a_route_that_leaves_no_binary_exits_non_zero_naming_the_repair() {
    let bare = release_repository("update-vanished", NEWER_TAGS);
    let exe = brew_placed("update-vanished-bin");
    let current = brew_current(&exe);
    fs::create_dir_all(current.parent().unwrap()).unwrap();
    let nothing = scratch::path("update-vanished-nothing");
    let run = install(
        &exe,
        &bare,
        &[],
        &[
            ("ANK_STUB_INSTALLED", os(&nothing)),
            ("ANK_STUB_TARGET", os(&current)),
        ],
    );
    assert!(
        !current.exists(),
        "the stub left a binary at {}",
        current.display()
    );
    assert_eq!(
        run.code(),
        Some(9),
        "a route leaving no binary is not an update that landed:\n{}{}",
        run.stdout(),
        run.stderr()
    );
    let stderr = run.stderr();
    assert_names_the_executable(&stderr, " is missing after the install", &current);
    assert!(
        stderr.contains("-> brew upgrade haksolot/ank/ank"),
        "the refusal does not name the brew command that repairs it:\n{stderr}"
    );
}

/// **A binary that is there and does not answer `--version` fails the same
/// way**, and on the installer route the repair is the installer run again.
/// The installed file is a script exiting 1, which is why this one is POSIX
/// only; the case above runs on every platform.
#[cfg(unix)]
#[test]
fn an_installed_binary_that_does_not_answer_exits_non_zero_naming_the_repair() {
    let bare = release_repository("update-mute", NEWER_TAGS);
    let exe = placed("update-mute-bin", "bin");
    let mute = scratch::dir("update-mute-build").join("ank");
    fs::write(&mute, "#!/bin/sh\nexit 1\n").unwrap();
    make_executable(&mute);
    let run = install(&exe, &bare, &[], &[("ANK_STUB_INSTALLED", os(&mute))]);
    assert_eq!(run.code(), Some(9), "{}{}", run.stdout(), run.stderr());
    let stderr = run.stderr();
    assert_names_the_executable(&stderr, " did not answer --version after the install", &exe);
    assert!(
        stderr.contains(&format!(
            "curl -fsSL {} | sh -s -- --version v9000.10.0",
            install_sh_at("v9000.10.0")
        )),
        "the refusal does not name the installer that repairs it:\n{stderr}"
    );
}

/// The refusal names `exe`, compared as the filesystem resolves both and never
/// as strings: the binary names its running executable as the platform reports
/// it, which on Windows is all backslashes and may be the short name `TEMP`
/// spelled (`RUNNER~1`), where the test joined `/`-separated components.
/// The file is gone, so its directory is what gets resolved.
fn assert_names_the_executable(stderr: &str, tail: &str, exe: &Path) {
    let named = stderr
        .lines()
        .find_map(|l| {
            l.split_once("the route exited 0, and ")?
                .1
                .strip_suffix(tail)
        })
        .unwrap_or_else(|| {
            panic!("the refusal does not name the path that did not answer:\n{stderr}")
        });
    let named = Path::new(named);
    assert_eq!(named.file_name(), exe.file_name(), "{stderr}");
    assert_same_directory(
        &named.parent().unwrap().to_string_lossy(),
        exe.parent().unwrap(),
    );
}
