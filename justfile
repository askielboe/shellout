# Justfile for shellout development tasks
# Install just: cargo install just
# Run: just <recipe>

# Default recipe: show available commands
default:
    @just --list

# Run all tests
test:
    cargo test

# Run tests with output
test-verbose:
    cargo test -- --nocapture

# Build release binary
build:
    cargo build --release

# Run the TUI
run:
    cargo run --release -p shellout-tui --bin shellout

# Run the server
server:
    cargo run -p shellout-server

# Format code
fmt:
    cargo fmt

# Check formatting without changes
fmt-check:
    cargo fmt -- --check

# Run clippy lints
lint:
    cargo clippy --all-features -- -D warnings

# Run all checks (fmt, lint, test)
check: fmt-check lint test

# === Coverage ===

# Generate HTML coverage report and open in browser
coverage:
    ./scripts/coverage.sh --html

# Generate LCOV coverage report (for CI)
coverage-lcov:
    ./scripts/coverage.sh --lcov

# Check if coverage meets threshold (70%)
coverage-check:
    ./scripts/coverage.sh --check

# Print coverage summary
coverage-summary:
    ./scripts/coverage.sh --summary

# === Mutation Testing ===

# Run mutation tests on critical modules (~30 min)
mutants:
    ./scripts/mutants.sh --critical

# Run mutation tests on entire codebase (slow, hours)
mutants-full:
    ./scripts/mutants.sh --full

# Run mutation tests on recent changes
mutants-diff:
    ./scripts/mutants.sh --diff

# Run mutation tests on a specific file
mutants-file file:
    ./scripts/mutants.sh --file {{file}}

# === iOS ===

# Build shellout-core for iOS (simulator only, for development)
ios-dev:
    ./scripts/build-ios.sh --sim

# Build shellout-core for iOS (device + simulator, for release)
ios-ffi:
    ./scripts/build-ios.sh

# Run iOS Swift tests via SPM
ios-test:
    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer SDKROOT= /usr/bin/xcrun swift test --package-path ios

# Build iOS app (Xcode, simulator)
ios-build: ios-dev
    env -i HOME="$HOME" PATH="/usr/bin:/bin:/usr/sbin:/sbin" DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer /usr/bin/xcrun xcodebuild build -project ios/ShelloutBudget.xcodeproj -scheme ShelloutBudget -destination 'platform=iOS Simulator,name=iPhone 17 Pro' CODE_SIGNING_ALLOWED=NO | tail -20

# Generate Xcode project (requires xcodegen)
ios-xcode:
    cd ios && xcodegen generate

# Export database to iCloud Drive for iOS app
ios-export:
    cargo run --release -p shellout-tui --bin shellout -- export

# === Setup ===

# Install development tools
setup:
    @echo "Installing development tools..."
    cargo install cargo-llvm-cov
    cargo install --locked cargo-mutants
    rustup component add llvm-tools-preview
    @echo "Done! Tools installed."

# Clean build artifacts and coverage data
clean:
    cargo clean
    rm -rf mutants.out/
    rm -f lcov.info coverage.json

# === CI simulation ===

# Run what CI runs (coverage + threshold check)
ci: check coverage-check
    @echo "CI checks passed!"

# === k3s wrappers ===

# Build/push shellout-server image via ../k3s justfile
k3s-shellout-build version='':
    @cd ../k3s && if [ -n "{{version}}" ]; then just shellout-build "{{version}}"; else just shellout-build; fi

# Redeploy shellout-server via ../k3s justfile
k3s-shellout-redeploy:
    @cd ../k3s && just shellout-redeploy

# Build/push and deploy shellout-server via ../k3s justfile
k3s-shellout-build-deploy version='':
    @cd ../k3s && if [ -n "{{version}}" ]; then just shellout-build-deploy "{{version}}"; else just shellout-build-deploy; fi
