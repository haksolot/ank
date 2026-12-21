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
  homepage "https://github.com/haksolot/ank"
  version "0.9.6"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/haksolot/ank/releases/download/v0.9.6/ank-0.9.6-aarch64-apple-darwin.tar.gz"
      sha256 "d711bfb646b0b64000cd394f717150a4b236f1068fbcfcd53eb30eb3a6a70eb6"
    end

    on_intel do
      url "https://github.com/haksolot/ank/releases/download/v0.9.6/ank-0.9.6-x86_64-apple-darwin.tar.gz"
      sha256 "58158c17a21ccd966eabd6d873ceab68e140927176ace33db567fb69b88399a6"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/haksolot/ank/releases/download/v0.9.6/ank-0.9.6-aarch64-unknown-linux-musl.tar.gz"
      sha256 "e5977f5e23b7b7f08ca9eb4c2b10ab0054670f8b3f02b2c28273b8bb26775db9"
    end

    on_intel do
      url "https://github.com/haksolot/ank/releases/download/v0.9.6/ank-0.9.6-x86_64-unknown-linux-musl.tar.gz"
      sha256 "eb2f6ddc222fee25cae3cc9cc2981772d8ae91120a9d2b58bbf5fb118ed1cd61"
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
