#!/usr/bin/env bash
# Generate code coverage report locally
# Usage: ./scripts/coverage.sh [--html|--lcov|--json|--check]

set -euo pipefail

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Check if cargo-llvm-cov is installed
if ! command -v cargo-llvm-cov &> /dev/null; then
    echo -e "${YELLOW}Installing cargo-llvm-cov...${NC}"
    cargo install cargo-llvm-cov
fi

# Check if llvm-tools-preview is installed
if ! rustup component list | grep -q "llvm-tools-preview.*installed"; then
    echo -e "${YELLOW}Installing llvm-tools-preview...${NC}"
    rustup component add llvm-tools-preview
fi

MODE="${1:-html}"

case "$MODE" in
    --html|-h)
        echo -e "${GREEN}Generating HTML coverage report...${NC}"
        cargo llvm-cov --all-features --workspace --html
        echo -e "${GREEN}Report generated at: target/llvm-cov/html/index.html${NC}"

        # Try to open in browser
        if command -v open &> /dev/null; then
            open target/llvm-cov/html/index.html
        elif command -v xdg-open &> /dev/null; then
            xdg-open target/llvm-cov/html/index.html
        else
            echo "Open target/llvm-cov/html/index.html in your browser"
        fi
        ;;

    --lcov|-l)
        echo -e "${GREEN}Generating LCOV coverage report...${NC}"
        cargo llvm-cov --all-features --workspace --lcov --output-path lcov.info
        echo -e "${GREEN}Report generated at: lcov.info${NC}"
        ;;

    --json|-j)
        echo -e "${GREEN}Generating JSON coverage report...${NC}"
        cargo llvm-cov --all-features --workspace --json --output-path coverage.json
        echo -e "${GREEN}Report generated at: coverage.json${NC}"
        ;;

    --check|-c)
        echo -e "${GREEN}Checking coverage threshold (70% line coverage)...${NC}"
        if cargo llvm-cov --all-features --workspace --fail-under-lines 70; then
            echo -e "${GREEN}Coverage check passed!${NC}"
        else
            echo -e "${RED}Coverage check failed! Line coverage is below 70%${NC}"
            exit 1
        fi
        ;;

    --summary|-s)
        echo -e "${GREEN}Coverage summary:${NC}"
        cargo llvm-cov --all-features --workspace
        ;;

    *)
        echo "Usage: $0 [--html|--lcov|--json|--check|--summary]"
        echo ""
        echo "Options:"
        echo "  --html, -h     Generate HTML report and open in browser (default)"
        echo "  --lcov, -l     Generate LCOV format for CI integration"
        echo "  --json, -j     Generate JSON format for programmatic use"
        echo "  --check, -c    Check if coverage meets 70% threshold"
        echo "  --summary, -s  Print coverage summary to terminal"
        exit 1
        ;;
esac
