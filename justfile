# Justfile for shellout development tasks

# Default recipe: show available commands
default:
    @just --list

# === Development ===

# Watch mode with bacon (check + clippy + test)
dev:
    bacon

# Build release binary
build:
    cargo build --release

# Run the TUI
run:
    cargo run --release -p shellout-tui --bin shellout

# Run the server
server:
    cargo run -p shellout-server

# === Quality ===

# Run all tests
test:
    cargo nextest run

# Run tests with output
test-verbose:
    cargo nextest run --no-capture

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
    cargo llvm-cov --all-features --workspace --html
    @echo "Report: target/llvm-cov/html/index.html"
    @open target/llvm-cov/html/index.html 2>/dev/null || xdg-open target/llvm-cov/html/index.html 2>/dev/null || true

# Generate LCOV coverage report (for CI)
coverage-lcov:
    cargo llvm-cov --all-features --workspace --lcov --output-path lcov.info

# Check if coverage meets threshold (70%)
coverage-check:
    cargo llvm-cov --all-features --workspace --fail-under-lines 70

# === iOS ===

# Run iOS Swift tests via SPM
ios-test:
    DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer SDKROOT= /usr/bin/xcrun swift test --package-path ios

# === Deploy ===

# Build, push, and deploy shellout-server to k3s
deploy version='':
    @cd ../k3s && if [ -n "{{version}}" ]; then just shellout-build-deploy "{{version}}"; else just shellout-build-deploy; fi

# Build and push shellout-server image only
deploy-build version='':
    @cd ../k3s && if [ -n "{{version}}" ]; then just shellout-build "{{version}}"; else just shellout-build; fi

# Redeploy shellout-server with current image
deploy-redeploy:
    @cd ../k3s && just shellout-redeploy

# === Housekeeping ===

# Clean build artifacts and coverage data
clean:
    cargo clean
    rm -f lcov.info coverage.json

# Run what CI runs locally
ci: check coverage-check
    @echo "CI checks passed!"
