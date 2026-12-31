#!/usr/bin/env bash
# Refuse a feat pull request that adds, renames, copies or edits no file under
# openspec/changes/.
# Run as: check-feat-change.sh TITLE, with the files of the pull request on
# standard input, one "status<TAB>path" line each, with the statuses of the
# GitHub API.
set -euo pipefail
[ "$#" = 1 ] || {
    echo 'usage: check-feat-change.sh TITLE' >&2
    exit 2
}
title="$1"
[[ "$title" =~ ^feat(\([^\)]*\))?!?: ]] || exit 0

while IFS=$'\t' read -r status path; do
    case "$status" in
        # An archived change arrives as a rename.
        added | renamed | copied | modified)
            case "$path" in openspec/changes/*) exit 0 ;; esac
            ;;
    esac
done

{
    printf 'a feat pull request must add or edit an OpenSpec change.\n'
    printf 'Commit the change folder, openspec/changes/<name>/, its tasks.md or its archive:\n'
    printf 'see "The work loop" in AGENTS.md.\n'
    printf 'If no behavior changes, give the title another type.\n'
    printf 'got: %s\n' "$title"
} >&2
exit 1
