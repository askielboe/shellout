{
  description = "Shellout - terminal-based personal finance manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, rust-overlay, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };

        # Rust 2024 edition requires 1.85+
        rustToolchain = pkgs.rust-bin.stable.latest.default.override {
          extensions = [ "rust-src" "rust-analyzer" "clippy" "llvm-tools" ];
          targets = [ "aarch64-apple-ios" "aarch64-apple-ios-sim" ];
        };
      in
      {
        devShells.default = pkgs.mkShell {
          buildInputs = [
            # Rust toolchain
            rustToolchain

            # Build dependencies
            pkgs.pkg-config
            pkgs.openssl

            # Build tools
            pkgs.just
            pkgs.cargo-llvm-cov
            pkgs.cargo-mutants

            # Development tools
            pkgs.rust-analyzer
          ] ++ pkgs.lib.optionals pkgs.stdenv.isDarwin [
            pkgs.apple-sdk
            pkgs.xcodegen
          ];

          shellHook = ''
            echo "shellout dev environment loaded"
            echo "  rust   : $(rustc --version)"
            echo "  cargo  : $(cargo --version)"
            echo "  just   : $(just --version)"
            echo ""
            echo "Run 'just' to see available commands."
          '';

          RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
        };

        packages.default = pkgs.rustPlatform.buildRustPackage {
          pname = "shellout";
          version = "0.1.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
        };
      }
    );
}
