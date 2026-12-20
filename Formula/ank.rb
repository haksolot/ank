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
  version "0.9.5"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/haksolot/ank/releases/download/v0.9.5/ank-0.9.5-aarch64-apple-darwin.tar.gz"
      sha256 "f6713f02f5feefd84f19cca991eda91e121dac85a1e4c3a90d4747103729e754"
    end

    on_intel do
      url "https://github.com/haksolot/ank/releases/download/v0.9.5/ank-0.9.5-x86_64-apple-darwin.tar.gz"
      sha256 "9b7332a4fad058cdff6bec42e4ee11a750d14ba0123a2a39fa014617066bd5b3"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/haksolot/ank/releases/download/v0.9.5/ank-0.9.5-aarch64-unknown-linux-musl.tar.gz"
      sha256 "d4d4b473628a1eb913255694b18a151470a739b7f4505fafcfd8e3f5642e5c98"
    end

    on_intel do
      url "https://github.com/haksolot/ank/releases/download/v0.9.5/ank-0.9.5-x86_64-unknown-linux-musl.tar.gz"
      sha256 "89e9b275f6f9c6adae200985d32bff0ce76c2fe773819cf0e4e68e261b7a3e34"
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
