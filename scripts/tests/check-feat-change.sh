#!/usr/bin/env bash
# Run as: bash scripts/tests/check-feat-change.sh CASE, for one of the cases
# below. Feeds scripts/check-feat-change.sh a title and a list of the files of a
# pull request, one "status<TAB>path" line each, as the workflow does.
set -Eeuo pipefail
REPO_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
test_case="${1:?name a test case}"
TEST_ROOT="$(mktemp -d)"
trap 'rm -rf "$TEST_ROOT"' EXIT

# check STATUS TITLE [LINE...]: the script exits STATUS for that pull request.
check() {
    local want="$1" title="$2" got=0
    shift 2
    printf '%b\n' "$@" |
        "$REPO_DIR/scripts/check-feat-change.sh" "$title" > "$TEST_ROOT/output" 2>&1 ||
        got="$?"
    if [ "$got" != "$want" ]; then
        printf 'title %s: exit %s, want %s\n' "$title" "$got" "$want" >&2
        cat "$TEST_ROOT/output" >&2
        exit 1
    fi
}

code='modified\tcrates/ariadne-core/src/lib.rs'
change='added\topenspec/changes/add-host-notes/proposal.md'

case "$test_case" in
    refuse)
        # Each form of the feat type, without a change.
        check 1 "feat: add host notes" "$code"
        check 1 "feat(ui): add host notes" "$code"
        check 1 "feat!: add host notes" "$code"
        check 1 "feat(ui)!: add host notes" "$code"
        check 1 "feat: add host notes" ''
        ;;
    refuse-other-files)
        # A deletion, or a file outside openspec/changes/, does not count.
        check 1 "feat: add host notes" 'removed\topenspec/changes/add-host-notes/tasks.md'
        check 1 "feat: add host notes" 'modified\topenspec/specs/hosts/spec.md'
        check 1 "feat: add host notes" 'added\tdocs/openspec/changes/note.md'
        ;;
    accept-change)
        check 0 "feat: add host notes" "$code" "$change"
        check 0 "feat(ui)!: add host notes" "$change"
        ;;
    accept-edit)
        check 0 "feat: add host notes" "$code" 'modified\topenspec/changes/add-host-notes/tasks.md'
        ;;
    accept-archive)
        archived='openspec/changes/archive/2026-12-31-add-host-notes/proposal.md'
        check 0 "feat: add host notes" "added\t$archived"
        check 0 "feat: add host notes" "renamed\t$archived"
        check 0 "feat: add host notes" "copied\t$archived"
        ;;
    accept-other-types)
        for type in fix perf revert docs refactor test chore style build ci; do
            check 0 "$type: change it" "$code"
            check 0 "$type(ui)!: change it" "$code"
        done
        check 0 "chore: release 1.2.0" "$code"
        check 0 "chore(deps): bump serde" "$code"
        check 0 "fix: keep the feat: label" "$code"
        ;;
    message)
        check 1 "feat: add host notes" "$code"
        grep -Fq 'openspec/changes/<name>/' "$TEST_ROOT/output"
        grep -Fq 'The work loop' "$TEST_ROOT/output"
        ;;
    *)
        echo "unknown case: $test_case" >&2
        exit 2
        ;;
esac
