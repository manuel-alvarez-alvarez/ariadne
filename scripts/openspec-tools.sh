#!/usr/bin/env bash
# Run as: scripts/openspec-tools.sh [--if-stale]
# Writes the OpenSpec skills of Claude, Codex and Antigravity into this
# checkout, with the pinned CLI. Git ignores them. With --if-stale, does nothing
# when the files of the pinned version are there.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"

version="$(sed -n 's/^OPENSPEC_VERSION="\(.*\)"$/\1/p' scripts/openspec.sh)"
[ -n "$version" ] || { echo 'No OPENSPEC_VERSION in scripts/openspec.sh.' >&2; exit 1; }
# The version of the last generation, then a line for each folder, link and file
# that it wrote: its kind, what it holds, and its path. A kind "s" is a path that
# it left alone. It lives in the git directory of this worktree. A generation
# that stopped part way leaves "partial" for the version.
stamp="$(git rev-parse --git-path openspec-tools)"

current() {
    local line path
    [ -f "$stamp" ] || return 1
    {
        read -r line && [ "$line" = "$version" ] || return 1
        while read -r _ _ path; do
            [ -e "$path" ] || return 1
        done
    } < "$stamp"
}

if [ "${1:-}" = "--if-stale" ] && current; then
    exit 0
fi

# A write through a link lands outside the ignored paths, on a tracked file or
# in a folder of the user's or of Ariadne's.
for dir in .agents .agents/skills .claude .claude/skills; do
    if [ -L "$dir" ]; then
        echo "$dir is a link: the OpenSpec tool files are not written through it." >&2
        exit 1
    fi
done

# Generate into an empty project, and move only the skills here: the CLI also
# writes to openspec/config.yaml and to the home folder, and neither is wanted.
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' HUP INT TERM
mkdir "$tmp/project"
if ! XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" \
    scripts/openspec.sh init --tools claude,codex,antigravity --scope project \
    --no-animation "$tmp/project" < /dev/null > "$tmp/log" 2>&1; then
    cat "$tmp/log" >&2
    exit 1
fi

# Codex and Antigravity read .agents/skills. Claude reads links in .claude/skills.
generated=()
for dir in .agents/skills .claude/skills; do
    found=0
    for path in "$tmp/project/$dir"/openspec* "$tmp/project/$dir"/.openspec-target; do
        [ -e "$path" ] || continue
        generated+=("${path#"$tmp/project/"}")
        found=1
    done
    [ "$found" = 1 ] || { echo "The OpenSpec CLI wrote no skill in $dir." >&2; exit 1; }
done

# The lines of the stamp for one path and all that is in it.
snapshot() {
    local entry
    find "$1" | LC_ALL=C sort | while IFS= read -r entry; do
        if [ -L "$entry" ]; then
            echo "l $(readlink "$entry") $entry"
        elif [ -d "$entry" ]; then
            echo "d - $entry"
        else
            echo "f $(git hash-object --no-filters -- "$entry") $entry"
        fi
    done
}

# What the earlier generation wrote, and the paths that it can hold.
if [ -f "$stamp" ]; then sed 1d "$stamp" > "$tmp/old"; else : > "$tmp/old"; fi
while read -r _ _ path; do
    case "$path" in
        .agents/skills/openspec* | .agents/skills/.openspec-target | .claude/skills/openspec*)
            echo "$path" | cut -d / -f 1-3
            ;;
    esac
done < "$tmp/old" > "$tmp/paths"
printf '%s\n' "${generated[@]}" >> "$tmp/paths"

# A path that git tracks is not ours to change. A file system can ignore case.
untracked() {
    [ -z "$(git ls-files -- ":(icase)$1")" ]
}

# Nor is a path that holds anything that no generation wrote there.
unchanged() {
    snapshot "$1" > "$tmp/now"
    ! grep -Fxv -f "$tmp/old" "$tmp/now" > /dev/null
}

# Claim the new paths before the first change, so a stopped run loses none.
{
    echo partial
    cat "$tmp/old"
    for path in "${generated[@]}"; do
        (cd "$tmp/project" && snapshot "$path")
    done
} > "$tmp/stamp"
cp "$tmp/stamp" "$stamp"

# Remove what a generation wrote and nothing changed since.
while read -r path; do
    if untracked "$path" && { [ -e "$path" ] || [ -L "$path" ]; } && unchanged "$path"; then
        rm -rf "$path"
    fi
done < <(LC_ALL=C sort -u "$tmp/paths")

# The files that git tracks under a path, in any case of its name. A file system
# that knows case has them at their own name only, so the stamp records that.
tracked() {
    git -c core.quotePath=false ls-files -- ":(icase)$1"
}

installed=()
left=()
for path in "${generated[@]}"; do
    if ! untracked "$path" || [ -e "$path" ] || [ -L "$path" ]; then
        echo "kept $path: it is tracked, or not as a generation wrote it."
        if [ -e "$path" ]; then left+=("$path"); fi
        while IFS= read -r file; do
            if [ -n "$file" ] && [ -e "$file" ]; then left+=("$file"); fi
        done <<EOF
$(tracked "$path")
EOF
        continue
    fi
    mkdir -p "$(dirname "$path")"
    # No link without its skill, which a kept path can leave missing.
    if [ -L "$tmp/project/$path" ] &&
        [ ! -e "$(dirname "$path")/$(readlink "$tmp/project/$path")" ]; then
        continue
    fi
    mv "$tmp/project/$path" "$path"
    installed+=("$path")
done
{
    printf '%s\n' "$version"
    for path in "${installed[@]+"${installed[@]}"}"; do
        snapshot "$path"
    done
    for path in "${left[@]+"${left[@]}"}"; do
        echo "s - $path"
    done
} > "$stamp"
printf 'generated the OpenSpec tool files (%s)\n' "$version"
