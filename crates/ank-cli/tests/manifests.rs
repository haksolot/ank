//! The Homebrew formula and the Scoop manifest, derived from a release
//! (TASK-733b9c3b636a, ADR-87138375d899).
//!
//! `Formula/ank.rb` and `bucket/ank.json` are written by
//! `.github/scripts/manifests.sh` from a version and the `.sha256` files the
//! release publishes, and by nothing else. These tests run the script the way
//! `release.yml` runs it, on checksums made up for the purpose, and compare
//! what it writes byte for byte with an independent rendering here: a url or a
//! hash that lands on the wrong platform is a different file, and a second run
//! on the same input must write the same bytes. The committed pair is held to
//! the same derivation, so a hand edit turns the suite red instead of reaching
//! a `brew install`.
//!
//! Reached as a module of `release_rows`, which declares it by path: the rows
//! the release builds and the files that install them are one question.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const REPO: &str = "https://github.com/haksolot/ank";

/// The archives the formula covers, in the order it names them.
const FORMULA_TARGETS: [&str; 4] = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-linux-musl",
];

/// The archive the manifest covers.
const MANIFEST_TARGET: &str = "x86_64-pc-windows-msvc";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

fn archive(version: &str, target: &str) -> String {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("ank-{version}-{target}.{ext}")
}

fn url(version: &str, target: &str) -> String {
    format!(
        "{REPO}/releases/download/v{version}/{}",
        archive(version, target)
    )
}

/// The formula the script must write, rendered here and not read from it.
fn formula(version: &str, hash: &BTreeMap<&str, String>) -> String {
    let block = |target: &str| {
        format!(
            "      url \"{}\"\n      sha256 \"{}\"\n",
            url(version, target),
            hash[target]
        )
    };
    format!(
        r##"# typed: false
# frozen_string_literal: true

# Written by .github/scripts/manifests.sh from the .sha256 files a release
# publishes, and rewritten by it for every release: the suite compares this
# file with what the script derives, so a hand edit turns it red.
#
#   brew tap haksolot/ank https://github.com/haksolot/ank
#   brew install haksolot/ank/ank
class Ank < Formula
  desc "Tasks and architecture decisions in your repo, behind one CLI agents can call"
  homepage "https://github.com/haksolot/ank"
  version "{version}"
  license "Apache-2.0"

  on_macos do
    on_arm do
{mac_arm}    end

    on_intel do
{mac_intel}    end
  end

  on_linux do
    on_arm do
{linux_arm}    end

    on_intel do
{linux_intel}    end
  end

  # The archive wraps its files in a directory named after itself, and
  # Homebrew stages inside that directory.
  def install
    bin.install "ank"
  end

  test do
    assert_match version.to_s, shell_output("#{{bin}}/ank --version")
  end
end
"##,
        mac_arm = block("aarch64-apple-darwin"),
        mac_intel = block("x86_64-apple-darwin"),
        linux_arm = block("aarch64-unknown-linux-musl"),
        linux_intel = block("x86_64-unknown-linux-musl"),
    )
}

/// The manifest the script must write.
fn manifest(version: &str, hash: &str) -> String {
    let target = MANIFEST_TARGET;
    format!(
        r###"{{
    "##": "Written by .github/scripts/manifests.sh from the .sha256 files a release publishes, and rewritten by it for every release: the suite compares this file with what the script derives, so a hand edit turns it red.",
    "version": "{version}",
    "description": "Tasks and architecture decisions in your repo, behind one CLI any coding agent can call.",
    "homepage": "https://github.com/haksolot/ank",
    "license": "Apache-2.0",
    "architecture": {{
        "64bit": {{
            "url": "{url}",
            "hash": "{hash}",
            "extract_dir": "ank-{version}-{target}"
        }}
    }},
    "bin": "ank.exe"
}}
"###,
        url = url(version, target),
    )
}

/// A made-up hash per archive, distinct so a swapped pair cannot pass.
fn hashes() -> BTreeMap<&'static str, String> {
    FORMULA_TARGETS
        .iter()
        .chain([MANIFEST_TARGET].iter())
        .enumerate()
        .map(|(i, t)| (*t, format!("{:x}", i + 10).repeat(64)))
        .collect()
}

/// A root holding the script, and a directory of `.sha256` files written the
/// way the release writes them: `sha256sum` text mode for the tarballs, and the
/// binary-mode `*` the Windows runner's `sha256sum` puts before the zip.
fn checksums(dir: &Path, version: &str, hash: &BTreeMap<&str, String>) {
    fs::create_dir_all(dir).unwrap();
    for (target, h) in hash {
        let name = archive(version, target);
        let sep = if target.contains("windows") {
            " *"
        } else {
            "  "
        };
        fs::write(
            dir.join(format!("{name}.sha256")),
            format!("{h}{sep}{name}\n"),
        )
        .unwrap();
    }
}

/// The bash that runs the script: on Windows, the one Git for Windows ships
/// beside the git on `PATH`, since a bare `bash` there may be WSL's launcher,
/// which runs nothing without a distribution (measured on windows-latest, run
/// 50678536573). `git --exec-path` is `<git>/mingw64/libexec/git-core`.
fn bash() -> PathBuf {
    if cfg!(windows) {
        let out = Command::new("git").arg("--exec-path").output().unwrap();
        let exec = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
        let git = exec
            .ancestors()
            .nth(3)
            .unwrap_or_else(|| panic!("git --exec-path {} has no root", exec.display()));
        let bash = git.join("bin").join("bash.exe");
        assert!(
            bash.is_file(),
            "no Git for Windows bash at {}",
            bash.display()
        );
        bash
    } else {
        PathBuf::from("bash")
    }
}

fn run(root: &Path, version: &str, sums: &Path) -> Output {
    Command::new(bash())
        .arg(self::root().join(".github/scripts/manifests.sh"))
        .arg(version)
        .arg(sums)
        .arg(root)
        .output()
        .unwrap()
}

fn assert_ok(out: &Output) {
    assert!(
        out.status.success(),
        "manifests.sh exited {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn scratch_root(what: &str) -> PathBuf {
    let dir = crate::scratch::dir(what);
    fs::create_dir_all(dir.join("Formula")).unwrap();
    fs::create_dir_all(dir.join("bucket")).unwrap();
    fs::write(dir.join("Formula/ank.rb"), "stale\n").unwrap();
    fs::write(dir.join("bucket/ank.json"), "stale\n").unwrap();
    dir
}

#[test]
fn the_script_writes_both_files_from_the_release_checksums_byte_for_byte() {
    let dir = scratch_root("manifests-bytes");
    let sums = dir.join("sums");
    let hash = hashes();
    checksums(&sums, "1.2.3", &hash);

    let out = run(&dir, "1.2.3", &sums);
    assert_ok(&out);
    assert_eq!(read(&dir.join("Formula/ank.rb")), formula("1.2.3", &hash));
    assert_eq!(
        read(&dir.join("bucket/ank.json")),
        manifest("1.2.3", &hash[MANIFEST_TARGET])
    );
    // Byte for byte, and not only once CRLF is folded: the script writes LF on
    // every platform, which is what the committed pair carries.
    assert!(!fs::read(dir.join("Formula/ank.rb"))
        .unwrap()
        .contains(&b'\r'));
    assert!(!fs::read(dir.join("bucket/ank.json"))
        .unwrap()
        .contains(&b'\r'));
}

#[test]
fn a_second_run_on_the_same_input_changes_nothing() {
    let dir = scratch_root("manifests-twice");
    let sums = dir.join("sums");
    checksums(&sums, "1.2.3", &hashes());

    assert_ok(&run(&dir, "1.2.3", &sums));
    let first = (
        fs::read(dir.join("Formula/ank.rb")).unwrap(),
        fs::read(dir.join("bucket/ank.json")).unwrap(),
    );
    let out = run(&dir, "1.2.3", &sums);
    assert_ok(&out);
    let second = (
        fs::read(dir.join("Formula/ank.rb")).unwrap(),
        fs::read(dir.join("bucket/ank.json")).unwrap(),
    );
    assert_eq!(first, second);
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("unchanged"),
        "the second run says it changed nothing: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// A missing checksum, a line that is not a sha256, and a file naming another
/// archive are each refused, and the files are left as they were: a formula
/// written from part of a release is a formula that installs nothing somewhere.
#[test]
fn a_checksum_missing_malformed_or_for_another_archive_is_refused_and_writes_nothing() {
    let cases: [(&str, fn(&Path)); 3] = [
        ("missing", |sums| {
            fs::remove_file(sums.join(format!(
                "{}.sha256",
                archive("1.2.3", "aarch64-unknown-linux-musl")
            )))
            .unwrap();
        }),
        ("malformed", |sums| {
            let name = archive("1.2.3", "x86_64-apple-darwin");
            fs::write(
                sums.join(format!("{name}.sha256")),
                format!("nothex  {name}\n"),
            )
            .unwrap();
        }),
        ("another", |sums| {
            let name = archive("1.2.3", MANIFEST_TARGET);
            let other = archive("1.2.2", MANIFEST_TARGET);
            fs::write(
                sums.join(format!("{name}.sha256")),
                format!("{} *{other}\n", "ab".repeat(32)),
            )
            .unwrap();
        }),
    ];
    for (what, spoil) in cases {
        let dir = scratch_root(&format!("manifests-refused-{what}"));
        let sums = dir.join("sums");
        checksums(&sums, "1.2.3", &hashes());
        spoil(&sums);

        let out = run(&dir, "1.2.3", &sums);
        assert!(
            !out.status.success(),
            "{what}: manifests.sh accepted it\nstdout: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        // The refusal is the script's own, and not a shell that never ran it.
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("manifests.sh: nothing written"),
            "{what}: not refused by manifests.sh: {stderr}"
        );
        assert_eq!(read(&dir.join("Formula/ank.rb")), "stale\n", "{what}");
        assert_eq!(read(&dir.join("bucket/ank.json")), "stale\n", "{what}");
    }
}

/// The value of the first line `<key> "<value>"` or `"<key>": "<value>"` after
/// `after`, read the way a reader of the file would find it.
fn quoted_after<'a>(text: &'a str, after: &str, key: &str) -> &'a str {
    let start = text
        .find(after)
        .unwrap_or_else(|| panic!("no {after:?} in the file"));
    text[start..]
        .lines()
        .find_map(|l| {
            let t = l.trim_start();
            let rest = t
                .strip_prefix(&format!("{key} \""))
                .or_else(|| t.strip_prefix(&format!("\"{key}\": \"")))?;
            Some(&rest[..rest.find('"')?])
        })
        .unwrap_or_else(|| panic!("no {key} after {after:?}"))
}

/// The committed pair is exactly what the script derives from the version and
/// the hashes it carries, so the only way to change it is to run the script.
#[test]
fn the_committed_formula_and_manifest_are_what_the_script_derives() {
    let committed_formula = read(&root().join("Formula/ank.rb"));
    let committed_manifest = read(&root().join("bucket/ank.json"));
    let version = quoted_after(&committed_formula, "class Ank", "version");
    assert_eq!(
        quoted_after(&committed_manifest, "{", "version"),
        version,
        "the formula and the manifest carry the same release"
    );
    let mut hash = BTreeMap::new();
    for target in FORMULA_TARGETS {
        let at = format!("{}\"", archive(version, target));
        hash.insert(
            target,
            quoted_after(&committed_formula, &at, "sha256").to_string(),
        );
    }
    hash.insert(
        MANIFEST_TARGET,
        quoted_after(&committed_manifest, "\"64bit\"", "hash").to_string(),
    );

    let dir = scratch_root("manifests-committed");
    let sums = dir.join("sums");
    checksums(&sums, version, &hash);
    assert_ok(&run(&dir, version, &sums));
    assert_eq!(read(&dir.join("Formula/ank.rb")), committed_formula);
    assert_eq!(read(&dir.join("bucket/ank.json")), committed_manifest);
}

/// The names `ank update` runs are the names these files answer to: the
/// formula is `ank` in the tap `haksolot/ank`, the manifest `ank` in the
/// bucket `ank`, and install.md gives the commands update.rs names.
#[test]
fn the_names_update_runs_are_the_names_the_files_and_the_page_give() {
    let update = read(&root().join("crates/ank-cli/src/update.rs"));
    assert!(update.contains("const BREW_FORMULA: &str = \"haksolot/ank/ank\";"));
    assert!(update.contains("single(\"scoop\", &[\"update\", \"ank\"])"));
    assert!(read(&root().join("Formula/ank.rb")).contains("class Ank < Formula"));
    assert!(root().join("bucket/ank.json").is_file());

    let page = read(&root().join("docs/install.md"));
    for command in [
        "brew tap haksolot/ank https://github.com/haksolot/ank",
        "brew install haksolot/ank/ank",
        "scoop bucket add ank https://github.com/haksolot/ank",
        "scoop install ank",
    ] {
        assert!(
            update.contains(command),
            "update.rs no longer names {command:?}"
        );
        assert!(
            page.contains(command),
            "docs/install.md does not give {command:?}"
        );
    }
}

/// The lines of the job `name` in release.yml.
fn job(text: &str, name: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| *l == format!("  {name}:"))
        .unwrap_or_else(|| panic!("release.yml: no job {name}"));
    let end = lines[start + 1..]
        .iter()
        .position(|l| {
            l.len() > 2
                && l.starts_with("  ")
                && !l.starts_with("   ")
                && !l.trim_start().starts_with('#')
                && l.ends_with(':')
        })
        .map_or(lines.len(), |i| start + 1 + i);
    lines[start..end]
        .iter()
        .filter(|l| !l.trim_start().starts_with('#'))
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
}

/// release.yml derives the pair after the build on every run, a dispatch
/// included, and pushes it to a branch named for the version only from the
/// job that already writes, under the default token, opening no pull request.
#[test]
fn the_release_derives_the_pair_after_the_build_and_pushes_it_only_from_a_tag() {
    let release = read(&root().join(".github/workflows/release.yml"));

    let derive = job(&release, "manifests");
    assert!(
        derive.contains("needs: build"),
        "manifests waits for the build"
    );
    assert!(
        !derive.contains("if:"),
        "manifests runs on a dispatch too, so the rehearsal runs the script"
    );
    assert!(derive.contains("bash .github/scripts/manifests.sh"));
    assert!(
        !derive.contains("contents: write") && !derive.contains("git push"),
        "the job that runs the script holds no write and pushes nothing"
    );

    let publish = job(&release, "publish");
    assert!(publish.contains("if: startsWith(github.ref, 'refs/tags/v')"));
    assert!(
        publish.contains("manifests"),
        "publish takes what manifests derived"
    );
    assert!(publish.contains("git push origin \"HEAD:refs/heads/manifests/v${version}\""));
    assert!(
        !publish.contains("pr create") && !publish.contains("pulls"),
        "the release opens no pull request: a human does"
    );
}

/// No workflow starts on a release event (ADR-24e306277bd4): the release is
/// made under the default token, and an event that token produces starts
/// nothing.
#[test]
fn no_workflow_triggers_on_a_release_event() {
    for entry in fs::read_dir(root().join(".github/workflows"))
        .unwrap()
        .flatten()
    {
        let text = read(&entry.path());
        let name = entry.file_name().to_string_lossy().to_string();
        let on: Vec<&str> = text
            .lines()
            .skip_while(|l| !l.starts_with("on:"))
            .skip(1)
            .take_while(|l| l.is_empty() || l.starts_with(' ') || l.starts_with('#'))
            .collect();
        assert!(
            !on.is_empty() || text.contains("on: "),
            "{name}: no on: block found"
        );
        assert!(
            !on.iter().any(|l| l.trim_start().starts_with("release")),
            "{name} triggers on a release event"
        );
    }
}

/// No workflow holds a personal token: every secret a workflow reads is the
/// run's own.
#[test]
fn no_workflow_reads_a_secret_beyond_the_runs_own_token() {
    for entry in fs::read_dir(root().join(".github/workflows"))
        .unwrap()
        .flatten()
    {
        let text = read(&entry.path());
        let name = entry.file_name().to_string_lossy().to_string();
        for (i, line) in text.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let mut rest = line;
            while let Some(at) = rest.find("secrets.") {
                let tail = &rest[at + "secrets.".len()..];
                assert!(
                    tail.starts_with("GITHUB_TOKEN"),
                    "{name}:{}: reads a secret other than the run's token: {line}",
                    i + 1
                );
                rest = tail;
            }
        }
    }
}
