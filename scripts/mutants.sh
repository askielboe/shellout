#!/usr/bin/env bash
# Run mutation testing locally
# Usage: ./scripts/mutants.sh [--critical|--full|--file <path>|--diff]

set -euo pipefail

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

# Check if cargo-mutants is installed
if ! command -v cargo-mutants &> /dev/null; then
    echo -e "${YELLOW}Installing cargo-mutants...${NC}"
    cargo install --locked cargo-mutants
fi

MODE="${1:-critical}"

# Critical modules for focused testing
CRITICAL_MODULES=(
    "src/components/budget/mod.rs"
    "src/suggestion.rs"
    "src/recurring.rs"
    "src/picker.rs"
    "src/models.rs"
    "src/utils.rs"
    "src/components/budget/calculations.rs"
)

print_summary() {
    echo ""
    echo -e "${CYAN}=== Mutation Testing Summary ===${NC}"

    local caught=0
    local missed=0
    local timeout=0

    if [ -f mutants.out/caught.txt ]; then
        caught=$(wc -l < mutants.out/caught.txt)
    fi
    if [ -f mutants.out/missed.txt ]; then
        missed=$(wc -l < mutants.out/missed.txt)
    fi
    if [ -f mutants.out/timeout.txt ]; then
        timeout=$(wc -l < mutants.out/timeout.txt)
    fi

    local total=$((caught + missed))

    if [ $total -gt 0 ]; then
        local score=$((caught * 100 / total))

        echo -e "Mutants caught:  ${GREEN}$caught${NC}"
        echo -e "Mutants missed:  ${RED}$missed${NC}"
        echo -e "Timeouts:        ${YELLOW}$timeout${NC}"
        echo -e "Mutation score:  ${CYAN}${score}%${NC}"

        if [ $missed -gt 0 ]; then
            echo ""
            echo -e "${RED}=== Surviving Mutants (bugs your tests didn't catch) ===${NC}"
            cat mutants.out/missed.txt
        fi
    else
        echo "No mutants were tested."
    fi
}

case "$MODE" in
    --critical|-c)
        echo -e "${GREEN}Running mutation tests on critical modules...${NC}"
        echo "Modules: ${CRITICAL_MODULES[*]}"
        echo ""

        # Build file arguments
        FILE_ARGS=""
        for module in "${CRITICAL_MODULES[@]}"; do
            if [ -f "$module" ]; then
                FILE_ARGS="$FILE_ARGS -f $module"
            fi
        done

        cargo mutants $FILE_ARGS --timeout 300 -- --all-features
        print_summary
        ;;

    --full|-f)
        echo -e "${YELLOW}Running FULL mutation tests (this will take a long time)...${NC}"
        echo ""

        cargo mutants --timeout 300 --jobs 2 -- --all-features
        print_summary
        ;;

    --file)
        if [ -z "${2:-}" ]; then
            echo -e "${RED}Error: --file requires a path argument${NC}"
            echo "Usage: $0 --file src/budget.rs"
            exit 1
        fi

        FILE_PATH="$2"
        echo -e "${GREEN}Running mutation tests on: $FILE_PATH${NC}"
        echo ""

        cargo mutants -f "$FILE_PATH" --timeout 300 -- --all-features
        print_summary
        ;;

    --diff|-d)
        echo -e "${GREEN}Running mutation tests on recent changes (last 5 commits)...${NC}"
        echo ""

        cargo mutants --in-diff HEAD~5..HEAD --timeout 300 -- --all-features
        print_summary
        ;;

    --help|-h|*)
        echo "Usage: $0 [--critical|--full|--file <path>|--diff]"
        echo ""
        echo "Options:"
        echo "  --critical, -c        Test critical modules only (default, ~30 min)"
        echo "  --full, -f            Test entire codebase (slow, hours)"
        echo "  --file <path>         Test a specific file"
        echo "  --diff, -d            Test only recently changed code (last 5 commits)"
        echo "  --help, -h            Show this help"
        echo ""
        echo "Critical modules tested with --critical:"
        for module in "${CRITICAL_MODULES[@]}"; do
            echo "  - $module"
        done
        echo ""
        echo "Results are saved to mutants.out/"
        ;;
esac
