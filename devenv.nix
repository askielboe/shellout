{ pkgs, ... }: {
  cachix.enable = false;

  languages.rust = {
    enable = true;
    channel = "stable";
    targets = [ "aarch64-apple-ios" "aarch64-apple-ios-sim" ];
    components = [ "rust-src" "rust-analyzer" "clippy" "llvm-tools" ];
  };

  packages = with pkgs; [
    just
    cargo-llvm-cov
    cargo-mutants
    cargo-nextest
    bacon
    pkg-config
    openssl
  ] ++ lib.optionals stdenv.isDarwin [
    apple-sdk
    xcodegen
  ];

  enterShell = ''
    echo "shellout dev environment loaded"
    echo "  rust   : $(rustc --version)"
    echo "  cargo  : $(cargo --version)"
    echo "  just   : $(just --version)"
    echo ""
    echo "Run 'just' to see available commands."
  '';
}
