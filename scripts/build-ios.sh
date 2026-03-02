#!/bin/bash
# Build shellout-core for iOS and generate Swift bindings.
#
# Usage:
#   ./scripts/build-ios.sh          # Build for both device + simulator
#   ./scripts/build-ios.sh --sim    # Simulator only (faster, for development)
#
# This script is also called automatically by Xcode via the build phase.
# It skips rebuilding if Rust sources haven't changed.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
IOS_DIR="$ROOT_DIR/ios"
GEN_DIR="$IOS_DIR/Generated"
STAMP_FILE="$ROOT_DIR/target/.ios-build-stamp"

SIM_ONLY=false
if [[ "${1:-}" == "--sim" ]]; then
    SIM_ONLY=true
fi

# Check if rebuild is needed (compare Rust source mtimes against stamp file)
needs_rebuild() {
    [[ ! -f "$STAMP_FILE" ]] && return 0
    [[ ! -f "$GEN_DIR/shellout_core.swift" ]] && return 0
    # Check if any Rust source is newer than the stamp
    if find "$ROOT_DIR/shellout-core/src" -name '*.rs' -newer "$STAMP_FILE" | grep -q .; then
        return 0
    fi
    return 1
}

if ! needs_rebuild; then
    echo "==> shellout-core iOS build is up to date, skipping."
    exit 0
fi

# Use Xcode's toolchain for iOS cross-compilation
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
XCRUN="/usr/bin/xcrun"

# Ensure cargo is on PATH (needed when called from Xcode build phase)
if ! command -v cargo &>/dev/null; then
    export PATH="$HOME/.cargo/bin:$HOME/.nix-profile/bin:/nix/var/nix/profiles/default/bin:$PATH"
    # Source nix if available
    [[ -f "$HOME/.nix-profile/etc/profile.d/nix.sh" ]] && source "$HOME/.nix-profile/etc/profile.d/nix.sh" 2>/dev/null || true
fi

cd "$ROOT_DIR"

if [[ "$SIM_ONLY" == false ]]; then
    echo "==> Building shellout-core for aarch64-apple-ios (device)..."
    IOS_SDK="$($XCRUN --sdk iphoneos --show-sdk-path)"
    SDKROOT="$IOS_SDK" \
    CC="$($XCRUN --sdk iphoneos --find clang)" \
    AR="$($XCRUN --sdk iphoneos --find ar)" \
    BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$IOS_SDK -target aarch64-apple-ios" \
    cargo build -p shellout-core --lib --release --target aarch64-apple-ios
fi

echo "==> Building shellout-core for aarch64-apple-ios-sim (simulator)..."
SIM_SDK="$($XCRUN --sdk iphonesimulator --show-sdk-path)"
SDKROOT="$SIM_SDK" \
CC="$($XCRUN --sdk iphonesimulator --find clang)" \
AR="$($XCRUN --sdk iphonesimulator --find ar)" \
BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$SIM_SDK -target aarch64-apple-ios-simulator" \
cargo build -p shellout-core --lib --release --target aarch64-apple-ios-sim

echo "==> Building uniffi-bindgen (host)..."
cargo build -p shellout-core --bin uniffi-bindgen --release

echo "==> Generating Swift bindings..."
mkdir -p "$GEN_DIR"
./target/release/uniffi-bindgen generate \
    --library target/aarch64-apple-ios-sim/release/libshellout_core.a \
    --language swift \
    --out-dir "$GEN_DIR"

echo "==> Creating XCFramework..."
rm -rf "$IOS_DIR/ShelloutCore.xcframework"

HEADERS_DIR="$GEN_DIR/headers"
mkdir -p "$HEADERS_DIR"
cp "$GEN_DIR/shellout_coreFFI.h" "$HEADERS_DIR/"
cp "$GEN_DIR/shellout_coreFFI.modulemap" "$HEADERS_DIR/module.modulemap"

if [[ "$SIM_ONLY" == true ]]; then
    $XCRUN xcodebuild -create-xcframework \
        -library target/aarch64-apple-ios-sim/release/libshellout_core.a \
            -headers "$HEADERS_DIR" \
        -output "$IOS_DIR/ShelloutCore.xcframework"
else
    $XCRUN xcodebuild -create-xcframework \
        -library target/aarch64-apple-ios/release/libshellout_core.a \
            -headers "$HEADERS_DIR" \
        -library target/aarch64-apple-ios-sim/release/libshellout_core.a \
            -headers "$HEADERS_DIR" \
        -output "$IOS_DIR/ShelloutCore.xcframework"
fi

# Update stamp file
mkdir -p "$(dirname "$STAMP_FILE")"
touch "$STAMP_FILE"

echo "==> Done!"
