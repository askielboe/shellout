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
# Manifests live in k8s/. Image is built locally with docker buildx and
# pushed to ghcr.io/askielboe/shellout-server. See k8s/build-and-deploy.sh
# for the underlying logic.

# Build multi-arch image, push to GHCR, apply manifests, rollout-restart
deploy version='':
    ./k8s/build-and-deploy.sh {{version}}

# Build multi-arch image and push to GHCR; do not touch the cluster
deploy-build version='':
    ./k8s/build-and-deploy.sh --build-only {{version}}

# Apply manifests + rollout-restart, reusing the current :latest image
deploy-rollout:
    ./k8s/build-and-deploy.sh --deploy-only

# kubectl apply k8s/ only (no rollout, no rebuild) -- for manifest-only edits
deploy-apply:
    kubectl apply -f k8s/00-namespace.yaml \
                  -f k8s/10-pvc.yaml \
                  -f k8s/20-deployment.yaml \
                  -f k8s/30-service.yaml \
                  -f k8s/40-ingress.yaml

# Tail server logs
deploy-logs:
    kubectl -n shellout logs -f deployment/shellout-server

# Show current deployment status
deploy-status:
    kubectl -n shellout get pods,deployment,svc,ingress,pvc

# === Housekeeping ===

# Clean build artifacts and coverage data
clean:
    cargo clean
    rm -f lcov.info coverage.json

# Run what CI runs locally
ci: check coverage-check
    @echo "CI checks passed!"
