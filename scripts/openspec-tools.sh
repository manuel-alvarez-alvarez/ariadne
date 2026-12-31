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
# The version of the last generation, then each file, link and folder that it
# wrote. It lives in the git directory of this worktree. A generation that
# stopped part way leaves "partial" for the version, over the paths it may own.
stamp="$(git rev-parse --git-path openspec-tools)"

current() {
    local line path
    [ -f "$stamp" ] || return 1
    {
        read -r line && [ "$line" = "$version" ] || return 1
        while read -r path; do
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

# The paths that an earlier generation wrote.
if [ -f "$stamp" ]; then sed 1d "$stamp" > "$tmp/old"; else : > "$tmp/old"; fi

# A path that git tracks is not ours to change.
untracked() {
    [ -z "$(git ls-files -- "$1")" ]
}

# Nor is a path that exists and that no generation wrote.
install=()
for path in "${generated[@]}"; do
    untracked "$path" || continue
    if { [ -e "$path" ] || [ -L "$path" ]; } && ! grep -Fxq -- "$path" "$tmp/old"; then
        echo "kept $path: no generation wrote it."
        continue
    fi
    install+=("$path")
done

# Claim the new paths before the first change, so a stopped run loses none.
{
    echo partial
    cat "$tmp/old"
    for path in "${install[@]+"${install[@]}"}"; do
        (cd "$tmp/project" && find "$path")
    done
} > "$tmp/stamp"
cp "$tmp/stamp" "$stamp"

while read -r path; do
    case "$path" in
        .agents/skills/openspec* | .agents/skills/.openspec-target | .claude/skills/openspec*)
            if untracked "$path"; then rm -rf "$path"; fi
            ;;
    esac
done < "$tmp/old"

for path in "${install[@]+"${install[@]}"}"; do
    mkdir -p "$(dirname "$path")"
    mv "$tmp/project/$path" "$path"
done
{
    printf '%s\n' "$version"
    if [ "${#install[@]}" -gt 0 ]; then find "${install[@]}"; fi
} > "$stamp"
printf 'generated the OpenSpec tool files (%s)\n' "$version"
