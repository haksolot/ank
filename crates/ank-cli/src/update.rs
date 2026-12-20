//! `update`: whether a newer release of this binary exists, and the route that
//! installs it (ADR-35a57bfe4cde, §4).
//!
//! **Only this verb reaches the network for the question.** No other verb
//! checks for a newer release or announces one: a notice printed by every verb
//! would be traffic and output every agent pays for on every run (ADR-f3d1).
//!
//! **The latest release is read with `git ls-remote --tags --refs`**, which is
//! plumbing ADR-9307e5d214a7 admits, against the repository releases are
//! published from. `ANK_UPDATE_REPOSITORY` names another one, a mirror
//! included, and it is the same seam the suite points at a bare repository.

use crate::cli::{CliError, Invocation, Result};
use crate::json::Obj;
use ank_contract::ExitCode;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where releases are published, and so where their tags are read.
pub const REPOSITORY: &str = "https://github.com/haksolot/ank";

/// The environment variable naming another repository to read releases from.
pub const REPOSITORY_VAR: &str = ank_contract::env::ANK_UPDATE_REPOSITORY;

/// A release version, compared per component as numbers: 0.10.0 is above
/// 0.9.0, which a comparison of strings gets backwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl Version {
    /// `MAJOR.MINOR.PATCH`, three runs of digits and nothing else.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.');
        let mut next = || {
            let part = parts.next()?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            part.parse::<u64>().ok()
        };
        let version = Version(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }

    /// A tag of the exact release form `vMAJOR.MINOR.PATCH`, or `None` for any
    /// other tag: a pre-release, a two-component tag or a name like `latest`
    /// is not a release, however high it reads.
    pub fn of_tag(tag: &str) -> Option<Version> {
        Version::parse(tag.strip_prefix('v')?)
    }

    /// The version this binary was built with, which `ank --version` prints
    /// first.
    pub fn running() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the package version is MAJOR.MINOR.PATCH")
    }
}

/// The highest release among `tags`, every tag of another form ignored.
pub fn latest<S: AsRef<str>>(tags: &[S]) -> Option<Version> {
    tags.iter()
        .filter_map(|t| Version::of_tag(t.as_ref()))
        .max()
}

/// The repository releases are read from.
pub fn repository() -> String {
    std::env::var(REPOSITORY_VAR)
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| REPOSITORY.to_string())
}

pub fn run(inv: &Invocation, cwd: &Path, out: &mut dyn Write) -> Result<ExitCode> {
    restore_ratifications(inv, cwd, out);
    if !inv.has("--check") {
        return install(inv, cwd, out);
    }
    if inv.has("--version") {
        return Err(CliError::new(
            ExitCode::Generic,
            "--version with --check: --check reports the latest release and installs none",
        )
        .with_hint("ank update --check"));
    }
    let repository = repository();
    let running = Version::running();
    let latest = latest(&crate::git::tags_of(cwd, &repository)?);
    let newer = latest.is_some_and(|l| l > running);
    if inv.json() {
        let latest = latest.map(|l| l.to_string());
        let doc = Obj::document()
            .str("current", &running.to_string())
            .opt_str("latest", latest.as_deref())
            .bool("newer", newer)
            .finish();
        let _ = writeln!(out, "{doc}");
        return Ok(ExitCode::Ok);
    }
    let _ = writeln!(out, "{}", report(running, latest, newer, &repository));
    Ok(ExitCode::Ok)
}

/// Restores the ratification refs the corpus around `cwd` names and has lost,
/// before anything about releases (ADR-5e47007a75be, TASK-6e3f8f0049e9).
///
/// **Local, and it installs nothing**, which is what keeps ADR-35a57bfe4cde
/// whole: the objects are read from this repository and no network is asked.
/// It runs with or without `--check`, and before the release half, so a
/// release half that then refuses -- a binary under a cargo target directory
/// -- has already restored what it could. Outside a corpus there is nothing to
/// restore and nothing is said.
///
/// One line per ref, on its own: on standard output, or on standard error
/// under `--json`, whose standard output is the release document alone. A
/// failure to restore is not this verb's refusal: `check` goes on naming the
/// command that does it.
fn restore_ratifications(inv: &Invocation, cwd: &Path, out: &mut dyn Write) {
    let Ok(repo) = crate::repo::discover(cwd) else {
        return;
    };
    let Ok(restored) = crate::human::restore_ratify_refs(&repo) else {
        return;
    };
    for (name, tag) in restored {
        let line = format!("restored {name} at {tag}, the anchor its entity file names");
        if inv.json() {
            eprintln!("{line}");
        } else {
            let _ = writeln!(out, "{line}");
        }
    }
}

/// Where the installers are fetched from: the raw files of this repository, at
/// a ref [`installer_ref`] chooses.
const RAW: &str = "https://raw.githubusercontent.com/haksolot/ank";

/// The last release whose tagged installer `update` does not fetch.
///
/// Up to it, `update` piped the script on `main` whatever it installed, and a
/// tagged script that old may not take the flags `update` passes; so for those
/// releases the default branch stays the route, as it was.
const MAIN_UP_TO: Version = Version(0, 9, 4);

/// The ref the installer for `version` is read at: the tag `v<version>` it
/// installs, which is immutable and is what the release workflow tested,
/// rather than whatever `main` holds at that second (GitHub #789).
fn installer_ref(version: Version) -> String {
    if version > MAIN_UP_TO {
        format!("v{version}")
    } else {
        "main".to_string()
    }
}

fn installer_url(version: Version, file: &str) -> String {
    format!("{RAW}/{}/{file}", installer_ref(version))
}

/// The npm package, whose tree holds the platform binary on a global install.
const NPM_PACKAGE: &str = "@haksolot/ank";

/// The Homebrew formula, by the tap this repository is added as.
const BREW_FORMULA: &str = "haksolot/ank/ank";

/// The route that placed a binary, and so the one that replaces it
/// (ADR-35a57bfe4cde).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Route {
    /// A keg under a Homebrew prefix's `Cellar`: brew owns it, and `installed`
    /// is `<prefix>/opt/ank/...`, where the binary brew upgrades to is found
    /// again, the keg it runs from being the old version's.
    Homebrew { installed: PathBuf },
    /// A version directory under a Scoop root's `apps`: scoop owns it, and
    /// `installed` is the same file under `apps/ank/current`.
    Scoop { installed: PathBuf },
    /// A path in the Nix store, which is immutable: nothing is installed here.
    Nix,
    /// Inside the npm package's tree, which no release is published to any
    /// more: nothing is installed here either.
    Npm,
    /// Any other released binary: the installer for this platform, told the
    /// directory the running executable is in.
    Installer,
}

/// `--version`, as the release it names: `v0.8.0` and `0.8.0` are one request,
/// as they are to both installers.
fn named_version(raw: &str) -> Result<Version> {
    Version::parse(raw.strip_prefix('v').unwrap_or(raw)).ok_or_else(|| {
        CliError::new(
            ExitCode::Generic,
            format!("--version {raw}: a release is MAJOR.MINOR.PATCH, with or without a leading v"),
        )
        .with_hint("ank update --check")
    })
}

/// Whether `exe` sits under a directory cargo builds into.
///
/// **Recognised by what cargo writes there, not by a directory name**: every
/// target directory carries a `CACHEDIR.TAG` cargo signs as its own, whatever
/// `CARGO_TARGET_DIR` called it, and a directory merely named `target` holds a
/// released binary as legitimately as any other.
fn under_cargo_target(exe: &Path) -> bool {
    exe.ancestors().skip(1).any(|dir| {
        std::fs::read_to_string(dir.join("CACHEDIR.TAG"))
            .is_ok_and(|tag| tag.contains("created by cargo"))
    })
}

/// The route that placed `exe`, read from where the file is, since that is
/// where the route put it, and never by asking a package manager: no process
/// is started to decide.
///
/// Homebrew by `Cellar/ank/<version>/` (an `opt` link, not the keg, is where
/// the next version is found); Scoop by `apps/ank/<version>/`, compared without
/// case as Windows compares; Nix by `nix/store/`; npm by a
/// `node_modules/@haksolot/ank` directory holding it (npm/ank/bin/wrapper.js
/// resolves the platform binary out of the package's own tree). The installer
/// otherwise.
fn route_of(exe: &Path) -> Route {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let (scope, name) = NPM_PACKAGE.split_once('/').expect("a scoped package");
    if parts
        .windows(3)
        .any(|w| w[0] == "node_modules" && w[1] == scope && w[2] == name)
    {
        return Route::Npm;
    }
    if parts.windows(2).any(|w| w[0] == "nix" && w[1] == "store") {
        return Route::Nix;
    }
    // The component that names the version, and the path above `Cellar` or
    // `apps` and below the version, rebuilt around the stable name.
    let rebuild = |at: usize, stable: &[&str]| -> Option<PathBuf> {
        if at + 3 >= parts.len() {
            return None;
        }
        let mut path: PathBuf = exe.components().take(at).collect();
        path.extend(stable);
        path.extend(exe.components().skip(at + 3));
        Some(path)
    };
    if let Some(at) = parts
        .windows(2)
        .position(|w| w[0] == "Cellar" && w[1] == "ank")
    {
        if let Some(installed) = rebuild(at, &["opt", "ank"]) {
            return Route::Homebrew { installed };
        }
    }
    if let Some(at) = parts
        .windows(2)
        .position(|w| w[0].eq_ignore_ascii_case("apps") && w[1].eq_ignore_ascii_case("ank"))
    {
        let apps = parts[at].as_str();
        let ank = parts[at + 1].as_str();
        if let Some(installed) = rebuild(at, &[apps, ank, "current"]) {
            return Route::Scoop { installed };
        }
    }
    Route::Installer
}

/// The route of the running executable, read from the path it resolves to: a
/// Homebrew or Nix profile reaches the binary through a link, which some
/// platforms report as the running executable.
fn route_of_running(exe: &Path) -> Route {
    match route_of(exe) {
        Route::Installer => std::fs::canonicalize(exe)
            .map(|real| route_of(&real))
            .unwrap_or(Route::Installer),
        route => route,
    }
}

/// The refusal on a route where `update` installs nothing: a binary in the Nix
/// store, or one inside the npm package.
fn refused_route(exe: &Path, route: &Route) -> Option<CliError> {
    match route {
        Route::Nix => Some(
            CliError::new(
                ExitCode::Prerequisite,
                format!(
                    "{} is in the Nix store, which is immutable: nix replaces it, and update installs nothing",
                    exe.display()
                ),
            )
            .with_hint("nix profile upgrade ank"),
        ),
        Route::Npm => Some(
            CliError::new(
                ExitCode::Prerequisite,
                format!(
                    "{} is inside the npm package, and npm no longer carries ank: update installs nothing, install it by one of these routes and remove the npm install",
                    exe.display()
                ),
            )
            .with_hint(
                [
                    "curl -fsSL https://raw.githubusercontent.com/haksolot/ank/main/install.sh | sh",
                    "irm https://raw.githubusercontent.com/haksolot/ank/main/install.ps1 | iex",
                    "brew tap haksolot/ank https://github.com/haksolot/ank && brew install haksolot/ank/ank",
                    "scoop bucket add ank https://github.com/haksolot/ank; scoop install ank",
                    "nix profile install github:haksolot/ank",
                    "npm uninstall -g @haksolot/ank",
                ]
                .join("\n  -> "),
            ),
        ),
        _ => None,
    }
}

/// Installs a release through the route that placed the running binary.
fn install(inv: &Invocation, cwd: &Path, out: &mut dyn Write) -> Result<ExitCode> {
    if inv.json() {
        return Err(CliError::new(
            ExitCode::Generic,
            "--json: update without --check returns no document, the route writes to the same stdout",
        )
        .with_hint("ank update --check --json"));
    }
    let exe = std::env::current_exe().map_err(|e| {
        CliError::new(
            ExitCode::Environment,
            format!("the running executable cannot be located: {e}"),
        )
    })?;
    if under_cargo_target(&exe) {
        return Err(CliError::new(
            ExitCode::Prerequisite,
            format!(
                "{} is a build under a cargo target directory, placed by no route that could replace it",
                exe.display()
            ),
        )
        .with_hint("cargo build"));
    }
    let route = route_of_running(&exe);
    if let Some(refusal) = refused_route(&exe, &route) {
        return Err(refusal);
    }
    if let (Some(raw), Some(command)) = (inv.value("--version"), package_manager(&route)) {
        return Err(CliError::new(
            ExitCode::Generic,
            format!(
                "--version {raw}: a package manager placed this binary, and it installs the release its own formula or manifest carries"
            ),
        )
        .with_hint(command));
    }
    let running = Version::running();
    let version = match inv.value("--version") {
        Some(raw) => named_version(raw)?,
        None => {
            let repository = repository();
            let latest = latest(&crate::git::tags_of(cwd, &repository)?);
            match latest {
                Some(latest) if latest > running => latest,
                _ => {
                    let _ = writeln!(out, "{}", report(running, latest, false, &repository));
                    return Ok(ExitCode::Ok);
                }
            }
        }
    };
    let dir = exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let (mut children, shown) = match &route {
        Route::Homebrew { .. } => single("brew", &["upgrade", BREW_FORMULA])?,
        Route::Scoop { .. } => single("scoop", &["update", "ank"])?,
        Route::Nix | Route::Npm => unreachable!("refused above"),
        Route::Installer => installer(version, &dir)?,
    };
    let _ = writeln!(out, "installing {version} over {running}: {shown}");
    let _ = out.flush();

    let aside = set_aside(&exe, &route)?;
    let code = children.wait(&shown);
    if let Some(aside) = &aside {
        if code != Some(0) && !exe.exists() {
            let _ = std::fs::rename(aside, &exe);
        }
    }
    match code {
        Some(0) => {
            let installed = match &route {
                Route::Homebrew { installed } | Route::Scoop { installed } => installed,
                _ => &exe,
            };
            if let Some(line) = skills_line(installed, &shown, out)? {
                let _ = writeln!(out, "{line}");
            }
            Ok(ExitCode::Ok)
        }
        // **The route failing is this verb failing, and its code is the
        // answer**, which is `skills --install`'s reasoning about npx: none of
        // ank's codes means what the installer meant.
        Some(code) => {
            eprintln!("{shown} exited {code}");
            let _ = out.flush();
            std::process::exit(code);
        }
        None => Err(CliError::new(
            ExitCode::Generic,
            format!("{shown} was stopped by a signal before it exited"),
        )),
    }
}

/// The processes a route runs, started, and whose exit is the route's.
struct Children(Vec<(String, std::process::Child)>);

impl Children {
    /// Every child waited on; the code is the last non-zero one in pipeline
    /// order, so `curl` failing with `sh` then running an empty script is
    /// still a failure, and `sh` failing is the installer's own code.
    fn wait(&mut self, shown: &str) -> Option<i32> {
        let mut code = Some(0);
        for (name, child) in &mut self.0 {
            match child.wait() {
                Ok(status) => match status.code() {
                    Some(0) => {}
                    other => code = other,
                },
                Err(e) => {
                    eprintln!("{name} ({shown}): {e}");
                    code = Some(ExitCode::Environment.code());
                }
            }
        }
        code
    }
}

fn not_on_path(program: &str, shown: &str) -> CliError {
    CliError::new(
        ExitCode::Environment,
        format!("{program} is not on PATH, and this binary's route needs it"),
    )
    .with_hint(shown.to_string())
}

fn start(program: &Path, shown: &str, command: &mut Command) -> Result<std::process::Child> {
    command.spawn().map_err(|e| {
        CliError::new(
            ExitCode::Environment,
            format!("cannot run {}: {e}", program.display()),
        )
        .with_hint(shown.to_string())
    })
}

/// The command a package manager upgrades ank with, on its routes.
fn package_manager(route: &Route) -> Option<String> {
    match route {
        Route::Homebrew { .. } => Some(format!("brew upgrade {BREW_FORMULA}")),
        Route::Scoop { .. } => Some("scoop update ank".to_string()),
        _ => None,
    }
}

/// One package manager started with `args`, its own record of what it placed
/// kept true by letting it do the placing.
fn single(program: &str, args: &[&str]) -> Result<(Children, String)> {
    let shown = format!("{program} {}", args.join(" "));
    let path = crate::skills::on_path(program).ok_or_else(|| not_on_path(program, &shown))?;
    let child = start(
        &path,
        &shown,
        Command::new(&path).args(args).stdin(Stdio::null()),
    )?;
    Ok((Children(vec![(program.to_string(), child)]), shown))
}

/// The installer for this platform, fetched the way the README fetches it.
///
/// **On Linux and macOS, `curl -fsSL <install.sh> | sh -s -- ...`**, as two
/// processes joined by a pipe this one makes, so no shell parses the directory.
/// **On Windows, PowerShell handed the README's line as `-EncodedCommand`**:
/// base64 of UTF-16LE is what it reads there, and no quoting rule of cmd or of
/// PowerShell's own command line can reach inside it. The directory is quoted
/// once, as a PowerShell literal.
fn installer(version: Version, dir: &Path) -> Result<(Children, String)> {
    let tag = format!("v{version}");
    let dir_text = dir.to_string_lossy().to_string();
    if cfg!(windows) {
        let install_ps1 = installer_url(version, "install.ps1");
        let script = format!(
            "& ([scriptblock]::Create((irm {install_ps1}))) -Version {tag} -Dir '{}' -NoWelcome",
            dir_text.replace('\'', "''")
        );
        let shown = format!("powershell -Command \"{script}\"");
        let program = crate::skills::on_path("powershell")
            .or_else(|| crate::skills::on_path("pwsh"))
            .ok_or_else(|| not_on_path("powershell", &shown))?;
        let child = start(
            &program,
            &shown,
            Command::new(&program)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-EncodedCommand",
                    &encoded_command(&script),
                ])
                .stdin(Stdio::null()),
        )?;
        return Ok((Children(vec![("powershell".into(), child)]), shown));
    }
    let install_sh = installer_url(version, "install.sh");
    let shown =
        format!("curl -fsSL {install_sh} | sh -s -- --version {tag} --dir {dir_text} --no-welcome");
    let curl = crate::skills::on_path("curl").ok_or_else(|| not_on_path("curl", &shown))?;
    let sh = crate::skills::on_path("sh").ok_or_else(|| not_on_path("sh", &shown))?;
    let mut fetch = start(
        &curl,
        &shown,
        Command::new(&curl)
            .args(["-fsSL", install_sh.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped()),
    )?;
    let script = fetch.stdout.take().expect("stdout was piped");
    let run = start(
        &sh,
        &shown,
        Command::new(&sh)
            .args(["-s", "--", "--version", &tag, "--dir"])
            .arg(dir)
            .arg("--no-welcome")
            .stdin(Stdio::from(script)),
    );
    let run = match run {
        Ok(run) => run,
        Err(e) => {
            let _ = fetch.kill();
            let _ = fetch.wait();
            return Err(e);
        }
    };
    Ok((
        Children(vec![("curl".into(), fetch), ("sh".into(), run)]),
        shown,
    ))
}

/// `script` as PowerShell's `-EncodedCommand` reads it: base64 of UTF-16LE.
///
/// Padded with trailing spaces to a length whose encoding carries no `=`, which
/// cmd would otherwise read as an argument delimiter if the program found on
/// PATH is a batch file.
fn encoded_command(script: &str) -> String {
    let mut units: Vec<u16> = script.encode_utf16().collect();
    while !units.len().is_multiple_of(3) {
        units.push(u16::from(b' '));
    }
    let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                text.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// **On Windows, the running executable is renamed aside before the
/// installer writes**: a running `.exe` cannot be overwritten there, and it can
/// be renamed. Elsewhere nothing moves, since the installer replaces the file
/// and the running process keeps the one it opened; and a package manager
/// writes a new version directory beside the one running, so on its routes
/// nothing moves either. An aside a previous update left is removed first,
/// since the process that held it is gone.
fn set_aside(exe: &Path, route: &Route) -> Result<Option<PathBuf>> {
    if !cfg!(windows) || *route != Route::Installer {
        return Ok(None);
    }
    let name = format!(
        "{}.old",
        exe.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "ank.exe".into())
    );
    let aside = exe.with_file_name(&name);
    let _ = std::fs::remove_file(&aside);
    std::fs::rename(exe, &aside).map_err(|e| {
        CliError::new(
            ExitCode::Environment,
            format!(
                "{} cannot be moved aside to {} before the install: {e}",
                exe.display(),
                aside.display()
            ),
        )
    })?;
    Ok(Some(aside))
}

/// The one line naming `ank skills --install`, when the binary now at `exe`
/// carries another skill revision than this one. It is never run from here
/// (ADR-35a57bfe4cde): it chains npx and the network behind a verb that was
/// asked to update a binary.
///
/// **A binary that does not answer `--version` is the update failing**, at 9,
/// whatever the route exited with: npm once exited 0 having removed the old
/// platform package and installed none, and an agent reading the code would
/// believe the update landed. `repair` is the command that installs it again.
fn skills_line(exe: &Path, repair: &str, out: &mut dyn Write) -> Result<Option<String>> {
    let output = Command::new(exe)
        .arg("--version")
        .stdin(Stdio::null())
        .output();
    let text = match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => {
            let _ = out.flush();
            let state = if exe.exists() {
                "did not answer --version"
            } else {
                "is missing"
            };
            return Err(CliError::new(
                ExitCode::Environment,
                format!(
                    "the route exited 0, and {} {state} after the install",
                    exe.display()
                ),
            )
            .with_hint(repair.to_string()));
        }
    };
    let installed = text.lines().next().unwrap_or_default();
    let _ = writeln!(out, "installed: {installed}");
    let Some(revision) = skill_revision(installed) else {
        return Ok(None);
    };
    Ok((revision != env!("ANK_SKILL")).then(|| {
        format!(
            "the skills changed ({} to {revision}): ank skills --install installs them",
            env!("ANK_SKILL")
        )
    }))
}

/// The revision in `ank X (commit, skill <revision>)`.
fn skill_revision(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("skill ")?;
    rest.split(')').next().map(str::trim)
}

/// The two versions in a column, then the answer in one line.
fn report(running: Version, latest: Option<Version>, newer: bool, repository: &str) -> String {
    let latest_text = latest.map_or_else(|| "none".to_string(), |l| l.to_string());
    let answer = match latest {
        None => format!("no release is published at {repository}"),
        Some(_) if newer => "a newer release exists: ank update installs it".to_string(),
        Some(_) => "up to date".to_string(),
    };
    format!("running  {running}\nlatest   {latest_text}\n{answer}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_per_component_as_numbers() {
        assert!(Version::of_tag("v0.10.0") > Version::of_tag("v0.9.0"));
        assert_eq!(
            latest(&["v0.9.0", "v0.10.0", "v0.2.0"]),
            Some(Version(0, 10, 0))
        );
    }

    #[test]
    fn only_the_exact_release_form_is_a_release() {
        for tag in [
            "v1.0.0-rc.1",
            "v1.0",
            "1.0.0",
            "v1.0.0.0",
            "latest",
            "v1..0",
            "v+1.0.0",
            "vx.0.0",
        ] {
            assert_eq!(Version::of_tag(tag), None, "{tag}");
        }
        assert_eq!(latest::<&str>(&[]), None);
    }

    #[test]
    fn the_encoded_command_is_base64_of_utf16le_with_no_padding() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        let encoded = encoded_command("irm x");
        assert!(!encoded.contains('='), "{encoded}");
        // "irm x " in UTF-16LE.
        assert_eq!(encoded, "aQByAG0AIAB4ACAA");
    }

    #[test]
    fn the_npm_tree_is_recognised_by_where_the_file_is() {
        assert_eq!(
            route_of(Path::new(
                "/usr/lib/node_modules/@haksolot/ank/node_modules/@haksolot/ank-linux-x64-musl/bin/ank"
            )),
            Route::Npm
        );
        assert_eq!(
            route_of(Path::new("/home/u/.local/bin/ank")),
            Route::Installer
        );
        assert_eq!(
            route_of(Path::new(
                "/x/node_modules/@haksolot/ank-linux-x64-musl/bin/ank"
            )),
            Route::Installer
        );
    }

    #[test]
    fn a_package_manager_is_recognised_by_where_it_put_the_file() {
        assert_eq!(
            route_of(Path::new("/opt/homebrew/Cellar/ank/0.9.5/bin/ank")),
            Route::Homebrew {
                installed: PathBuf::from("/opt/homebrew/opt/ank/bin/ank")
            }
        );
        assert_eq!(
            route_of(Path::new("/home/u/scoop/apps/ank/0.9.5/ank.exe")),
            Route::Scoop {
                installed: PathBuf::from("/home/u/scoop/apps/ank/current/ank.exe")
            }
        );
        assert_eq!(
            route_of(Path::new("/home/u/Scoop/Apps/Ank/current/ank.exe")),
            Route::Scoop {
                installed: PathBuf::from("/home/u/Scoop/Apps/Ank/current/ank.exe")
            }
        );
        assert_eq!(
            route_of(Path::new("/nix/store/0123abcd-ank-0.9.5/bin/ank")),
            Route::Nix
        );
        for other in [
            "/opt/homebrew/Cellar/ank",
            "/opt/homebrew/Cellar/other/1.0/bin/ank",
            "/srv/apps/ank",
            "/home/u/store/bin/ank",
        ] {
            assert_eq!(route_of(Path::new(other)), Route::Installer, "{other}");
        }
    }

    #[test]
    fn the_skill_revision_is_read_off_the_version_line() {
        assert_eq!(
            skill_revision("ank 0.8.0 (abc1234, skill 0123456789ab)"),
            Some("0123456789ab")
        );
        assert_eq!(skill_revision("ank 0.1.0"), None);
    }

    #[test]
    fn the_report_answers_in_its_last_line() {
        let r = report(Version(0, 7, 0), Some(Version(0, 8, 0)), true, "x");
        assert_eq!(
            r,
            "running  0.7.0\nlatest   0.8.0\na newer release exists: ank update installs it"
        );
        let r = report(Version(0, 7, 0), None, false, "https://example.com/ank");
        assert!(r.ends_with("no release is published at https://example.com/ank"));
    }
}
