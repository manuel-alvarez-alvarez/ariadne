#!/usr/bin/env bash
# Shared helpers for the hooks in this directory. Sourced, never executed.

# Pick the area of a repository-relative path by one rule, checked in order:
# openspec/ and the script that pins the OpenSpec CLI are OpenSpec, a *.md
# included; docs/, specs/, assets/, bench/, .github/ and *.md are no area
# wherever they are; ui/src-tauri/ is Tauri, ui/dashboard/ is its own package
# (dashboard), other ui/ is UI, and everything else is Rust.
githooks_area_for() {
    case "$1" in
        openspec/*|scripts/openspec.sh) echo openspec ;;
        docs/*|specs/*|assets/*|bench/*|.github/*|*.md) echo none ;;
        ui/src-tauri/*) echo tauri ;;
        ui/dashboard/*) echo dashboard ;;
        ui/*) echo ui ;;
        *) echo rust ;;
    esac
}

# The crate directory name of a path under crates/<crate>/, or empty.
githooks_crate_for() {
    case "$1" in
        crates/*/*)
            local rest
            rest="${1#crates/}"
            echo "${rest%%/*}"
            ;;
        *) echo "" ;;
    esac
}

# Copy the tracked files of COMMIT under each PATH into the new directory DIR:
#   githooks_copy_tree COMMIT DIR PATH...
# It writes each blob as Git stores it. `git archive` and a checkout both obey
# attributes, which can leave a file out or change its text.
githooks_copy_tree() {
    local commit="$1" dir="$2" mode type object path
    shift 2
    mkdir -p "$dir"
    git ls-tree -r -z --full-tree "$commit" -- "$@" > "$dir/.entries" || return 1
    while IFS=' ' read -r -d '' mode type object; do
        path="${object#*$'\t'}"
        object="${object%%$'\t'*}"
        # A submodule has no blob here to copy.
        [ "$type" = blob ] || return 1
        mkdir -p "$(dirname "$dir/$path")" || return 1
        case "$mode" in
            120000) ln -s "$(git cat-file blob "$object")" "$dir/$path" || return 1 ;;
            *) git cat-file blob "$object" > "$dir/$path" || return 1 ;;
        esac
        if [ "$mode" = 100755 ]; then
            chmod 755 "$dir/$path" || return 1
        fi
    done < "$dir/.entries"
    rm -f "$dir/.entries"
}

# Print a command, then run it. Print and exit 1 on the command that failed.
githooks_run() {
    local git_var

    printf '+ %s\n' "$*"
    if ! (
        while IFS= read -r git_var; do
            unset "$git_var"
        done <<EOF
$(git rev-parse --local-env-vars)
EOF
        "$@"
    ); then
        printf 'FAILED: %s\n' "$*" >&2
        exit 1
    fi
}
