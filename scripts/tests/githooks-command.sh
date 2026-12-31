#!/usr/bin/env bash
# Stand-in for cargo, npm, npx and shellcheck in the githooks boundary tests.
# Logs its own invocation and exits 1 only when TEST_FAIL names it exactly.
set -euo pipefail
tool="$(basename "$0")"
line="$tool"
if [ $# -gt 0 ]; then
    line="$tool $*"
fi
printf '%s\n' "$line" >> "$TEST_ROOT/commands"
if [ "${TEST_FAIL:-}" = "$line" ]; then
    printf '%s: stand-in failure\n' "$tool" >&2
    exit 1
fi

# `npx ... init ... PROJECT` writes the skill layout of the OpenSpec CLI into
# PROJECT. TEST_SKILL names the one skill, and TEST_INIT_FAIL fails the call.
if [ "$tool" = npx ] && [ "${3:-}" = init ]; then
    printf '%s\n' "${OPENSPEC_TELEMETRY:-unset}" >> "$TEST_ROOT/telemetry"
    # TEST_INIT_HOLD=1: the call starts a child and waits on it, as npm does on
    # a registry that does not answer. The child's pid goes to $TEST_ROOT/held.
    if [ "${TEST_INIT_HOLD:-}" = 1 ]; then
        sleep 30 &
        printf '%s\n' "$!" > "$TEST_ROOT/held"
        wait
    fi
    # TEST_INIT_STUBBORN=1: as TEST_INIT_HOLD, but the child ignores TERM.
    if [ "${TEST_INIT_STUBBORN:-}" = 1 ]; then
        (trap '' TERM; exec sleep 30) &
        printf '%s\n' "$!" > "$TEST_ROOT/held"
        wait
    fi
    if [ "${TEST_INIT_FAIL:-}" = 1 ]; then
        printf 'npx: stand-in failure\nsecond line\n' >&2
        exit 1
    fi
    for project in "$@"; do :; done
    skill="${TEST_SKILL:-openspec-explore}"
    mkdir -p "$project/.agents/skills/$skill" "$project/.claude/skills" "$project/openspec"
    printf 'generated\n' > "$project/.agents/skills/$skill/SKILL.md"
    printf 'claude\ncodex\nantigravity\n' > "$project/.agents/skills/.openspec-target"
    ln -s "../../.agents/skills/$skill" "$project/.claude/skills/$skill"
    printf 'skillsScope: project\n' >> "$project/openspec/config.yaml"
fi

if [ "${TEST_GIT_PROBE:-}" = 1 ] && [ "$tool" = cargo ]; then
    case "${1:-} ${2:-}" in
        'clippy '*|'nextest run') ;;
        *) exit 0 ;;
    esac
    git -C "$TEST_ROOT/foreign" update-ref refs/heads/githooks-probe HEAD
    git -C "$TEST_ROOT/foreign" read-tree --empty
    git -C "$TEST_ROOT/foreign" checkout -q --detach
fi

if [ "${TEST_CANDIDATE:-}" = 1 ]; then
    [ "$(git rev-parse --show-toplevel)" = "$(cd "$TEST_ROOT/repo" && pwd -P)" ]
    [ "$(git worktree list --porcelain | grep -c "^worktree ")" = 1 ]
    [ -f "$(git rev-parse --show-toplevel)/docs/candidate.md" ]
fi

# TEST_SIGNAL=LINE=FILE: running LINE creates FILE.
# TEST_AWAIT=LINE=FILE: running LINE waits up to 20 s for FILE, and fails
# without it.
if [ -n "${TEST_SIGNAL:-}" ] && [ "${TEST_SIGNAL%%=*}" = "$line" ]; then
    : > "${TEST_SIGNAL#*=}"
fi
if [ -n "${TEST_AWAIT:-}" ] && [ "${TEST_AWAIT%%=*}" = "$line" ]; then
    for _ in $(seq 200); do
        [ -e "${TEST_AWAIT#*=}" ] && break
        sleep 0.1
    done
    [ -e "${TEST_AWAIT#*=}" ]
fi
# TEST_HOLD=LINE: running LINE writes its pid to $TEST_ROOT/held and holds
# for at most 30 s, so a case can stop the hook while it runs.
if [ "${TEST_HOLD:-}" = "$line" ]; then
    printf '%s\n' "$$" > "$TEST_ROOT/held"
    exec sleep 30
fi

if [ "$line" = 'cargo machete .' ]; then
    case "${TEST_MUTATE:-}" in
        main-moved) git update-ref HEAD HEAD^ ;;
        main-changed) printf 'during checks\n' >> docs/seeded.md ;;
    esac
fi
