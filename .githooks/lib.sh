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
# attributes, which can leave a file out or change its text. It fails, and says
# why, where the copy cannot be the same as the commit.
githooks_copy_tree() {
    local commit="$1" dir="$2" tab entry mode object path file target
    local links=()
    shift 2
    tab="$(printf '\t')"
    mkdir -p "$dir"
    git ls-tree -r -z --full-tree "$commit" -- "$@" > "$dir/.entries" || return 1
    # An entry is `<mode> <type> <object><tab><path>`. Take it whole: a path can
    # start or end with a space.
    while IFS= read -r -d '' entry; do
        path="${entry#*"$tab"}"
        entry="${entry%%"$tab"*}"
        mode="${entry%% *}"
        object="${entry##* }"
        file="$dir/$path"
        # Two names can be one file where the file system ignores case.
        if [ -e "$file" ] || [ -L "$file" ]; then
            echo "$path has the same name as another file on this machine." >&2
            return 1
        fi
        mkdir -p "${file%/*}" || return 1
        case "$mode" in
            100644 | 100755)
                git cat-file blob "$object" > "$file" || return 1
                if [ "$mode" = 100755 ]; then
                    chmod 755 "$file" || return 1
                fi
                ;;
            120000)
                target="$(git cat-file blob "$object" && printf x)" || return 1
                ln -s "${target%x}" "$file" || return 1
                links+=("$path")
                ;;
            *)
                echo "$path is not a file or a link." >&2
                return 1
                ;;
        esac
    done < "$dir/.entries"
    rm -f "$dir/.entries"
    for path in "${links[@]+"${links[@]}"}"; do
        if ! node -e '
            const { realpathSync } = require("node:fs");
            const [dir, file] = process.argv.slice(1).map((name) => realpathSync(name));
            process.exit(file.startsWith(dir + "/") ? 0 : 1);
        ' "$dir" "$dir/$path" 2>/dev/null; then
            echo "$path is a link that leads out of: $*" >&2
            return 1
        fi
    done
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
