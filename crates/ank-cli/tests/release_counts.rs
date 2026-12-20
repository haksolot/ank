//! The counts the release page, the version script, the npm README and the
//! marketplace entry state, compared with what the script, the binary and the
//! release workflow give when they run. Each number is measured here, never
//! typed beside the prose that states it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap()
        .replace("\r\n", "\n")
}

/// The number a page spells out, as a word or as digits.
fn number(word: &str) -> Option<usize> {
    const WORDS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
    ];
    let w = word.to_ascii_lowercase();
    WORDS
        .iter()
        .position(|n| *n == w)
        .or_else(|| w.parse().ok())
}

/// The word after `prefix` in `text`, wherever `prefix` first occurs.
fn word_after<'a>(text: &'a str, prefix: &str) -> &'a str {
    let at = text
        .find(prefix)
        .unwrap_or_else(|| panic!("no {prefix:?} in the text"));
    text[at + prefix.len()..]
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap()
}

/// The packages `publish-npm` sends to the registry, read from the loop that
/// sends them, the wrapper `ank` left out.
fn published_platform_packages() -> Vec<String> {
    let workflow = read(".github/workflows/release.yml");
    let line = workflow
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("for p in ank-") && l.ends_with("; do"))
        .expect("the publish loop of release.yml");
    line["for p in ".len()..line.len() - "; do".len()]
        .split_whitespace()
        .filter(|p| *p != "ank")
        .map(str::to_string)
        .collect()
}

/// The script runs where bash is the shell a maintainer has; on Windows a bare
/// `bash` may be WSL's, which reads none of these paths.
#[cfg(unix)]
mod script {
    use super::*;

    fn run(version: &str) -> String {
        let out = Command::new("bash")
            .arg(root().join(".github/scripts/check-version.sh"))
            .arg(version)
            .arg(root())
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    /// The block under `$ bash .github/scripts/check-version.sh <v>` in
    /// docs/releasing.md: its version and its lines, up to the blank line.
    fn page_block() -> (String, Vec<String>) {
        let page = read("docs/releasing.md");
        let mut lines = page.lines();
        let command = lines
            .by_ref()
            .find(|l| {
                l.trim_start()
                    .starts_with("$ bash .github/scripts/check-version.sh ")
            })
            .expect("the check-version.sh block of docs/releasing.md");
        let version = command.split_whitespace().last().unwrap().to_string();
        let block = lines
            .take_while(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
            .collect();
        (version, block)
    }

    /// Every line the page shows under the command is one the script prints
    /// for that version, in the order it prints them; `...` stands for lines
    /// left out.
    #[test]
    fn the_release_page_shows_lines_the_script_prints() {
        let (version, block) = page_block();
        let printed = run(&version);
        let printed: Vec<&str> = printed.lines().map(str::trim).collect();
        let mut at = 0;
        for line in block.iter().filter(|l| *l != "...") {
            match printed[at..].iter().position(|p| p == line) {
                Some(i) => at += i + 1,
                None => panic!(
                    "docs/releasing.md shows {line:?}, which check-version.sh {version} \
                     does not print at that place:\n{}",
                    printed.join("\n")
                ),
            }
        }
    }

    /// The count of literals the script prints is the one the page shows on
    /// its agreeing line, and the one the page and the script's header comment
    /// state, with the number of files the script lists.
    #[test]
    fn the_page_and_the_script_header_state_the_count_the_script_prints() {
        let agrees = run(env!("CARGO_PKG_VERSION"));
        let total: usize = word_after(&agrees, "agrees with all ")
            .parse()
            .unwrap_or_else(|_| panic!("the tree disagrees with its own version: {agrees}"));

        let listed = run("0.0.0-never");
        let files: std::collections::BTreeSet<&str> = listed
            .lines()
            .skip(2)
            .take_while(|l| !l.trim().is_empty())
            .map(|l| l.split_whitespace().next().unwrap())
            .collect();

        let page = read("docs/releasing.md");
        assert!(
            page.contains(&format!("agrees with all {total} version literals`")),
            "docs/releasing.md does not show the agreeing line for {total} literals"
        );

        let header: String = read(".github/scripts/check-version.sh")
            .lines()
            .take_while(|l| l.starts_with('#'))
            .map(|l| l.trim_start_matches('#').trim().to_string() + " ")
            .collect();
        for (path, text) in [
            ("docs/releasing.md", page.replace('\n', " ")),
            (".github/scripts/check-version.sh header", header),
        ] {
            let lower = text.to_ascii_lowercase();
            let at = lower
                .find(" literals across ")
                .unwrap_or_else(|| panic!("{path} states no count of literals"));
            let stated = lower[..at].split_whitespace().last().unwrap();
            let across = word_after(&lower[at..], " literals across ");
            assert_eq!(
                (number(stated), number(across)),
                (Some(total), Some(files.len())),
                "{path} states {stated} literals across {across} files, \
                 the script prints {total} across {}",
                files.len()
            );
        }
    }
}

/// `npm/ank/README.md` names every platform package `publish-npm` sends, as
/// `<os> <arch>` in code, linux arm64 among them.
#[test]
fn the_npm_readme_names_every_platform_the_release_publishes() {
    let readme = read("npm/ank/README.md");
    let packages = published_platform_packages();
    assert!(
        packages.contains(&"ank-linux-arm64-musl".to_string()),
        "{packages:?}"
    );
    for package in packages {
        let mut parts = package.trim_start_matches("ank-").split('-');
        let os = parts.next().unwrap();
        let arch = parts.next().unwrap();
        let named = format!("`{os} {arch}`");
        assert!(
            readme.contains(&named),
            "npm/ank/README.md does not name {named}, which release.yml publishes as {package}"
        );
    }
}

/// The number of skills the README says `ank skills` lists is the number the
/// binary lists.
#[test]
fn the_npm_readme_counts_the_skills_the_binary_lists() {
    let out = Command::new(env!("CARGO_BIN_EXE_ank"))
        .arg("skills")
        .env_remove("HC_TERMINAL_ID")
        .output()
        .unwrap();
    assert!(out.status.success());
    let listed = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .take_while(|l| !l.trim().is_empty())
        .filter(|l| l.starts_with("ank"))
        .count();
    let readme = read("npm/ank/README.md").replace('\n', " ");
    let stated = word_after(&readme, "`ank skills` lists the ");
    assert_eq!(
        number(stated),
        Some(listed),
        "npm/ank/README.md says `ank skills` lists {stated}, the binary lists {listed}"
    );
}

/// The marketplace entry says what docs/install.md says the plugin carries:
/// the stub, and no count of skills.
#[test]
fn the_marketplace_entry_describes_the_stub_install_md_names() {
    assert!(
        read("docs/install.md").contains("so the plugin carries the\nstub alone"),
        "docs/install.md no longer says the plugin carries the stub alone"
    );
    let marketplace = read(".claude-plugin/marketplace.json");
    let description = marketplace
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("\"description\""))
        .unwrap()
        .to_ascii_lowercase();
    assert!(
        description.contains("stub"),
        "the plugin entry does not say it carries the stub: {description}"
    );
    for word in description.split(|c: char| !c.is_ascii_alphanumeric()) {
        assert!(
            number(word).is_none(),
            "the plugin entry states a count, {word}: {description}"
        );
    }
}
