# ank, built from source by Nix at whatever revision the flake is read at:
#
#   nix run github:haksolot/ank -- --version
#   nix profile install github:haksolot/ank
#
# The Rust is the one rust-toolchain.toml pins, read through rust-overlay, and
# the dependencies are the ones Cargo.lock locks, read through importCargoLock.
# So nothing here carries a hash a release has to bump: a release that leaves
# Cargo.lock alone changes no byte of this file. A git dependency in Cargo.lock
# would need an entry under cargoLock.outputHashes, and there is none today.
#
# The tests are left to cargo test and CI: they drive git and the binary in
# ways a build sandbox has no reason to allow. The binary reports `unknown` for
# its commit, since the sandbox holds the sources and no .git to ask.
{
  description = "ank: tasks and architecture decisions an agent can read, in the repository";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          inherit (pkgs) lib;
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
          ank = rustPlatform.buildRustPackage {
            pname = "ank";
            version = (lib.importTOML ./crates/ank-cli/Cargo.toml).package.version;
            # The workspace and the skills the build embeds, and nothing else,
            # so an edit to docs/ or .ank/ rebuilds nothing.
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./crates
                ./skill
              ];
            };
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [
              "--package"
              "ank-cli"
            ];
            doCheck = false;
            # nixpkgs exports LIBSQLITE3_SYS_USE_PKG_CONFIG=1, which makes
            # libsqlite3-sys link a system SQLite whatever its features say.
            # ank asks for the bundled one, FTS5 included, on every route, so
            # the variable goes before cargo runs.
            preBuild = "unset LIBSQLITE3_SYS_USE_PKG_CONFIG";
            meta = {
              description = "Tasks and architecture decisions an agent can read, in the repository";
              homepage = "https://github.com/haksolot/ank";
              license = lib.licenses.asl20;
              mainProgram = "ank";
              platforms = systems;
            };
          };
        in
        {
          inherit ank;
          default = ank;
        }
      );

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/ank";
          meta.description = "The ank CLI";
        };
      });

      # nix flake check builds the package on the system it runs on.
      checks = forAllSystems (pkgs: {
        ank = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      });
    };
}
