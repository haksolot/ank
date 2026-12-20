#!/usr/bin/env bash
#
# The Homebrew formula and the Scoop manifest, derived from a release.
#
#   manifests.sh <version> <checksums-dir> [root]
#
# <version> is the released version without its leading v. <checksums-dir>
# holds the .sha256 files the release publishes beside its archives, one per
# archive, as the `package` step of release.yml writes them with `sha256sum`.
# The script writes <root>/Formula/ank.rb and <root>/bucket/ank.json whole,
# from that version and those hashes and from nothing else, so a second run on
# the same input writes the same bytes (ADR-87138375d899).
#
# Every hash is read before anything is written: a missing file, a line that is
# not a sha256, or a file that names another archive refuses the run and
# leaves both files as they were. A formula written from part of a release is
# a formula that installs nothing on some machine.
#
# The version is not one of the literals check-version.sh counts, and that is
# deliberate: the pair is bumped by a pull request after the release exists,
# so at the moment a tag is checked it names the release before.
set -euo pipefail

version="${1:?usage: manifests.sh <version> <checksums-dir> [root]}"
sums="${2:?usage: manifests.sh <version> <checksums-dir> [root]}"
root="${3:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
version="${version#v}"

repo="https://github.com/haksolot/ank"

# The archives each file covers. The build matrix of release.yml is the list
# these must equal, and release_rows.rs compares them.
formula_targets="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl"
manifest_target="x86_64-pc-windows-msvc"

archive() {
  case "$1" in
    *windows*) echo "ank-${version}-$1.zip" ;;
    *) echo "ank-${version}-$1.tar.gz" ;;
  esac
}

url() {
  echo "${repo}/releases/download/v${version}/$(archive "$1")"
}

# The hash a .sha256 file carries for its archive. `sha256sum` writes
# "<hash>  <name>" in text mode and "<hash> *<name>" in binary mode, which is
# the mode the Windows runner's defaults to, so both are read. The name is
# compared too: a file renamed onto another archive's slot is a wrong hash
# with a right-looking path.
hash_of() {
  local name file line hash named
  name=$(archive "$1")
  file="${sums}/${name}.sha256"
  if [ ! -f "$file" ]; then
    echo "manifests.sh: no ${name}.sha256 in ${sums}" >&2
    return 1
  fi
  line=$(tr -d '\r' <"$file" | head -n 1)
  hash="${line%% *}"
  named="${line#* }"
  named="${named# }"
  named="${named#\*}"
  if ! [[ "$hash" =~ ^[0-9a-f]{64}$ ]]; then
    echo "manifests.sh: ${name}.sha256 does not start with a sha256: '${line}'" >&2
    return 1
  fi
  if [ "$named" != "$name" ]; then
    echo "manifests.sh: ${name}.sha256 is the checksum of '${named}'" >&2
    return 1
  fi
  echo "$hash"
}

failed=0
for target in $formula_targets $manifest_target; do
  # shellcheck disable=SC2034 # read back through eval below
  h=$(hash_of "$target") || {
    failed=1
    continue
  }
  # A variable per target, since the macOS runner's bash 3.2 has no
  # associative arrays.
  eval "hash_$(echo "$target" | tr -c 'a-z0-9\n' '_')=\$h"
done
if [ "$failed" -ne 0 ]; then
  echo "manifests.sh: nothing written: the checksums of v${version} are incomplete" >&2
  exit 1
fi

hash() {
  eval "echo \"\$hash_$(echo "$1" | tr -c 'a-z0-9\n' '_')\""
}

block() {
  printf '      url "%s"\n      sha256 "%s"\n' "$(url "$1")" "$(hash "$1")"
}

formula() {
  cat <<EOF
# typed: false
# frozen_string_literal: true

# Written by .github/scripts/manifests.sh from the .sha256 files a release
# publishes, and rewritten by it for every release: the suite compares this
# file with what the script derives, so a hand edit turns it red.
#
#   brew tap haksolot/ank https://github.com/haksolot/ank
#   brew install haksolot/ank/ank
class Ank < Formula
  desc "Tasks and architecture decisions in your repo, behind one CLI agents can call"
  homepage "${repo}"
  version "${version}"
  license "Apache-2.0"

  on_macos do
    on_arm do
$(block aarch64-apple-darwin)
    end

    on_intel do
$(block x86_64-apple-darwin)
    end
  end

  on_linux do
    on_arm do
$(block aarch64-unknown-linux-musl)
    end

    on_intel do
$(block x86_64-unknown-linux-musl)
    end
  end

  # The archive wraps its files in a directory named after itself, and
  # Homebrew stages inside that directory.
  def install
    bin.install "ank"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/ank --version")
  end
end
EOF
}

manifest() {
  cat <<EOF
{
    "##": "Written by .github/scripts/manifests.sh from the .sha256 files a release publishes, and rewritten by it for every release: the suite compares this file with what the script derives, so a hand edit turns it red.",
    "version": "${version}",
    "description": "Tasks and architecture decisions in your repo, behind one CLI any coding agent can call.",
    "homepage": "${repo}",
    "license": "Apache-2.0",
    "architecture": {
        "64bit": {
            "url": "$(url "$manifest_target")",
            "hash": "$(hash "$manifest_target")",
            "extract_dir": "ank-${version}-${manifest_target}"
        }
    },
    "bin": "ank.exe"
}
EOF
}

# Written to a sibling first and moved into place only when it differs, so a
# second run on the same input leaves the file, its bytes and its mtime alone.
write() {
  local path="$1" tmp
  mkdir -p "$(dirname "$path")"
  tmp="${path}.tmp.$$"
  cat >"$tmp"
  if [ -f "$path" ] && cmp -s "$tmp" "$path"; then
    rm -f "$tmp"
    echo "unchanged ${path#"$root"/}"
  else
    mv "$tmp" "$path"
    echo "wrote ${path#"$root"/} for v${version}"
  fi
}

formula | write "${root}/Formula/ank.rb"
manifest | write "${root}/bucket/ank.json"
