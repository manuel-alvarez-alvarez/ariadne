#!/usr/bin/env bash
# Run as: bash scripts/tests/githooks.sh CASE, for one of the cases below.
# Builds a throwaway $TEST_ROOT with a git repository copy and a fake PATH
# standing in for cargo, npm, npx and shellcheck, then drives the hooks
# under .githooks/ directly.
set -Eeuo pipefail
REPO_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
test_case="${1:?name a test case}"
export TEST_ROOT
TEST_ROOT="$(mktemp -d)"
trap 'rm -rf "$TEST_ROOT"' EXIT
trap 'printf "FAIL: %s (line %s)\n" "$test_case" "$LINENO"; cat "$TEST_ROOT/output" 2>/dev/null' ERR

mkdir -p "$TEST_ROOT/bin"
for tool in cargo npm npx shellcheck; do
    cp "$REPO_DIR/scripts/tests/githooks-command.sh" "$TEST_ROOT/bin/$tool"
    chmod 755 "$TEST_ROOT/bin/$tool"
done
export PATH="$TEST_ROOT/bin:$PATH"

# What the OpenSpec area runs, as the stand-in npx logs it.
OPENSPEC_VERSION="$(sed -n 's/^OPENSPEC_VERSION="\(.*\)"$/\1/p' "$REPO_DIR/scripts/openspec.sh")"
OPENSPEC_CHECK="npx --yes @fission-ai/openspec@$OPENSPEC_VERSION validate --all --strict"

# A synthetic repository with one file per area, and the hooks under test
# copied in from the real repository.
setup_repo() {
    mkdir -p "$TEST_ROOT/repo"/{.githooks,scripts/tests,crates/ariadne-core/src,ui/src,ui/src-tauri,ui/dashboard,docs,openspec/specs/seeded,ui/node_modules}
    git -C "$TEST_ROOT/repo" init -q -b main
    git -C "$TEST_ROOT/repo" config user.email test@example.com
    git -C "$TEST_ROOT/repo" config user.name "Test"
    cp "$REPO_DIR/.githooks/pre-commit" "$REPO_DIR/.githooks/pre-push" \
        "$REPO_DIR/.githooks/commit-msg" "$REPO_DIR/.githooks/lib.sh" \
        "$TEST_ROOT/repo/.githooks/"
    chmod 755 "$TEST_ROOT/repo/.githooks/"*
    cp "$REPO_DIR/scripts/check-commit-subject.sh" "$TEST_ROOT/repo/scripts/"
    cp "$REPO_DIR/scripts/install-githooks.sh" "$TEST_ROOT/repo/scripts/"
    cp "$REPO_DIR/scripts/tests/release-please-config.sh" "$TEST_ROOT/repo/scripts/tests/"
    chmod 755 "$TEST_ROOT/repo/scripts/install-githooks.sh"
    cp "$REPO_DIR/scripts/tests/githooks-command.sh" "$TEST_ROOT/repo/scripts/check-unused-rust"
    chmod 755 "$TEST_ROOT/repo/scripts/check-unused-rust"
    cp "$REPO_DIR/scripts/tests/githooks-command.sh" "$TEST_ROOT/repo/scripts/check-migrations.sh"
    chmod 755 "$TEST_ROOT/repo/scripts/check-migrations.sh"
    printf 'pub fn seeded() {}\n' > "$TEST_ROOT/repo/crates/ariadne-core/src/lib.rs"
    printf 'export const seeded = 1\n' > "$TEST_ROOT/repo/ui/src/seeded.ts"
    printf 'fn seeded() {}\n' > "$TEST_ROOT/repo/ui/src-tauri/seeded.rs"
    printf 'dashboard\n' > "$TEST_ROOT/repo/ui/dashboard/package.json"
    printf '# seeded\n' > "$TEST_ROOT/repo/docs/seeded.md"
    printf '# seeded\n' > "$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
    printf 'schema: spec-driven\n' > "$TEST_ROOT/repo/openspec/config.yaml"
    # The real wrapper: the stand-in npx logs the version it pins.
    cp "$REPO_DIR/scripts/openspec.sh" "$TEST_ROOT/repo/scripts/openspec.sh"
    chmod 755 "$TEST_ROOT/repo/scripts/openspec.sh"
    cat > "$TEST_ROOT/repo/release-please-config.json" <<'EOF'
{"changelog-sections":[{"type":"perf","section":"⚡ Performance","hidden":false},{"type":"ci","section":"Continuous integration","hidden":true}]}
EOF
    git -C "$TEST_ROOT/repo" add -A
    git -C "$TEST_ROOT/repo" commit -q -m "chore: seed repository"
}

setup_foreign_repo() {
    mkdir "$TEST_ROOT/foreign"
    git -C "$TEST_ROOT/foreign" init -q -b main
    git -C "$TEST_ROOT/foreign" config user.email test@example.com
    git -C "$TEST_ROOT/foreign" config user.name "Test"
    printf 'foreign\n' > "$TEST_ROOT/foreign/file"
    git -C "$TEST_ROOT/foreign" add file
    git -C "$TEST_ROOT/foreign" commit -q -m "chore: seed foreign repository"
}

# Add the post-checkout hook and its script to the synthetic repository, with
# the real .gitignore, and point git at the hooks.
setup_tools_repo() {
    setup_repo
    cp "$REPO_DIR/.githooks/post-checkout" "$TEST_ROOT/repo/.githooks/"
    cp "$REPO_DIR/scripts/openspec-tools.sh" "$TEST_ROOT/repo/scripts/"
    cp "$REPO_DIR/.gitignore" "$TEST_ROOT/repo/.gitignore"
    chmod 755 "$TEST_ROOT/repo/.githooks/post-checkout" "$TEST_ROOT/repo/scripts/openspec-tools.sh"
    git -C "$TEST_ROOT/repo" add -A
    git -C "$TEST_ROOT/repo" commit -q -m "chore: add the tool hook"
    git -C "$TEST_ROOT/repo" config core.hooksPath .githooks
}

add_worktree() {
    rm -f "$TEST_ROOT/commands"
    git -C "$TEST_ROOT/repo" worktree add -q "$TEST_ROOT/wt" -b wt-branch > "$TEST_ROOT/output" 2>&1
}

checkout_again() {
    rm -f "$TEST_ROOT/commands"
    git -C "$TEST_ROOT/wt" checkout -q -B again > "$TEST_ROOT/output" 2>&1
}

assert_clean_worktree() {
    [ -z "$(git -C "$TEST_ROOT/wt" status --porcelain --untracked-files=all)" ]
}

generation_count() {
    [ -f "$TEST_ROOT/commands" ] || { echo 0; return; }
    grep -c "^npx --yes @fission-ai/openspec@.* init --tools claude,codex,antigravity " \
        "$TEST_ROOT/commands" || true
}

# Drop one generated file, so the next checkout generates again.
refresh() {
    rm "$TEST_ROOT/wt/.agents/skills/.openspec-target"
    checkout_again
    [ "$(generation_count)" = 1 ]
}

# Stage one change and run pre-commit, with the command log reset first.
run_pre_commit_on() {
    printf '\n// changed\n' >> "$TEST_ROOT/repo/$1"
    git -C "$TEST_ROOT/repo" add "$1"
    rm -f "$TEST_ROOT/commands"
    if "$TEST_ROOT/repo/.githooks/pre-commit" > "$TEST_ROOT/output" 2>&1; then
        pre_commit_status=0
    else
        pre_commit_status=$?
    fi
}

no_command_matching() {
    ! grep -F "$1" "$TEST_ROOT/commands" > /dev/null 2>&1
}

# Fail unless the command log holds exactly these lines, in this order:
# neither a missing nor an extra command passes.
assert_commands() {
    diff <(printf '%s\n' "$@") "$TEST_ROOT/commands"
}

# pre-push runs its areas at once, so their commands reach the log in any
# order. Fail unless the log holds exactly these commands, and the hook's
# output names them in this order, each area's commands together.
assert_push_commands() {
    diff <(printf '%s\n' "$@" | sort) <(sort "$TEST_ROOT/commands")
    diff <(printf '%s\n' "$@") \
        <(sed -n 's/^+ //p' "$TEST_ROOT/output" \
            | sed -e "s#^scripts/openspec.sh validate --all --strict\$#$OPENSPEC_CHECK#" \
                -e 's#^scripts/##')
}

case "$test_case" in
    install)
        setup_repo
        bash "$TEST_ROOT/repo/scripts/install-githooks.sh" > "$TEST_ROOT/output" 2>&1
        [ "$(git -C "$TEST_ROOT/repo" config --get core.hooksPath)" = ".githooks" ]
        git -C "$TEST_ROOT/repo" worktree add -q "$TEST_ROOT/wt" -b wt-branch
        [ "$(git -C "$TEST_ROOT/wt" config --get core.hooksPath)" = ".githooks" ]
        printf '\n// linked worktree\n' >> "$TEST_ROOT/wt/ui/src/seeded.ts"
        git -C "$TEST_ROOT/wt" add ui/src/seeded.ts
        rm -f "$TEST_ROOT/commands"
        git -C "$TEST_ROOT/wt" commit -q -m "feat(ui): check a linked worktree"
        grep -Fx 'npx biome check src/seeded.ts' "$TEST_ROOT/commands"
        grep -Fx 'npm run typecheck' "$TEST_ROOT/commands"
        bash "$TEST_ROOT/repo/scripts/install-githooks.sh" > "$TEST_ROOT/output2" 2>&1
        grep -F 'already .githooks' "$TEST_ROOT/output2"
        ;;
    rust-commit)
        setup_repo
        run_pre_commit_on crates/ariadne-core/src/lib.rs
        [ "$pre_commit_status" = 0 ]
        grep -Fx 'cargo fmt --all -- --check' "$TEST_ROOT/commands"
        grep -Fx 'cargo clippy -p ariadne-core --all-targets -- -D warnings' "$TEST_ROOT/commands"
        no_command_matching npm
        ;;
    ui-commit)
        setup_repo
        run_pre_commit_on ui/src/seeded.ts
        [ "$pre_commit_status" = 0 ]
        grep -Fx 'npx biome check src/seeded.ts' "$TEST_ROOT/commands"
        grep -Fx 'npm run typecheck' "$TEST_ROOT/commands"
        no_command_matching cargo
        ;;
    ui-lock-commit)
        setup_repo
        printf '{"lockfileVersion":3}\n' > "$TEST_ROOT/repo/ui/package-lock.json"
        git -C "$TEST_ROOT/repo" add ui/package-lock.json
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-commit" > "$TEST_ROOT/output" 2>&1
        assert_commands 'npm run typecheck'
        ;;
    unicode-commit)
        setup_repo
        printf 'export const seeded = 2\n' > "$TEST_ROOT/repo/ui/src/café.ts"
        git -C "$TEST_ROOT/repo" add "ui/src/café.ts"
        rm -f "$TEST_ROOT/commands"
        if "$TEST_ROOT/repo/.githooks/pre-commit" > "$TEST_ROOT/output" 2>&1; then
            pre_commit_status=0
        else
            pre_commit_status=$?
        fi
        [ "$pre_commit_status" = 0 ]
        grep -Fx 'npx biome check src/café.ts' "$TEST_ROOT/commands"
        no_command_matching cargo
        ;;
    tauri-commit)
        setup_repo
        run_pre_commit_on ui/src-tauri/seeded.rs
        [ "$pre_commit_status" = 0 ]
        grep -Fx 'cargo fmt --all -- --check' "$TEST_ROOT/commands"
        no_command_matching npm
        no_command_matching clippy
        ;;
    docs-commit)
        setup_repo
        run_pre_commit_on docs/seeded.md
        [ "$pre_commit_status" = 0 ]
        [ ! -s "$TEST_ROOT/commands" ]
        ;;
    release-please-config-commit)
        setup_repo
        printf '\n' >> "$TEST_ROOT/repo/release-please-config.json"
        git -C "$TEST_ROOT/repo" add release-please-config.json
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-commit" > "$TEST_ROOT/output" 2>&1
        grep -Fx '+ bash scripts/tests/release-please-config.sh' "$TEST_ROOT/output"
        grep -Fx 'PASS: release-please-config' "$TEST_ROOT/output"
        ;;
    bad-subject)
        setup_repo
        printf 'Added a thing\n' > "$TEST_ROOT/bad-msg"
        printf 'feat(daemon): add a thing\n' > "$TEST_ROOT/good-msg"
        if "$TEST_ROOT/repo/.githooks/commit-msg" "$TEST_ROOT/bad-msg" > "$TEST_ROOT/output" 2>&1; then
            exit 1
        fi
        "$TEST_ROOT/repo/.githooks/commit-msg" "$TEST_ROOT/good-msg"
        ;;
    main-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '# candidate\n' > "$TEST_ROOT/repo/docs/candidate.md"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m 'docs: add candidate'
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rmdir "$TEST_ROOT/repo/ui/node_modules"
        export TEST_CANDIDATE=1
        printf 'HEAD %s refs/heads/main %s\n' "$head" "$base" |
            "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'npm ci' 'cargo audit' \
            'cargo build --locked --workspace --bins' \
            'cargo nextest run --workspace --profile ci' \
            'cargo test --doc --workspace' \
            'cargo clippy --workspace --all-targets -- -D warnings' \
            'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh' \
            'npm ci' 'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused' 'npm test' 'npm run test:browser' \
            'npm run build' \
            'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused' 'npm test' \
            'cargo fmt --all -- --check' 'cargo check' "$OPENSPEC_CHECK"
        grep -Fx 'cargo nextest run --workspace --profile ci' "$TEST_ROOT/commands"
        [ "$(grep -c '^npm test$' "$TEST_ROOT/commands")" = 2 ]
        # The ui build also builds the dashboard: the worktree has neither
        # node_modules, so both npm ci runs must come before it.
        [ "$(sed '/^npm run build$/q' "$TEST_ROOT/commands" | grep -cFx 'npm ci')" = 2 ]
        [ "$(git -C "$TEST_ROOT/repo" rev-parse HEAD)" = "$head" ]
        export TEST_FAIL='npm test'
        if printf 'HEAD %s refs/heads/main %s\n' "$head" "$base" |
            "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            exit 1
        fi
        ;;
    main-clean|main-dirty|main-staged|main-not-head|main-rewrite|main-moved|main-changed)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'ignored/\n' > "$TEST_ROOT/repo/.gitignore"
        git -C "$TEST_ROOT/repo" add .gitignore
        git -C "$TEST_ROOT/repo" commit -q -m 'chore: ignore artifacts'
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        mkdir "$TEST_ROOT/repo/ignored"
        printf 'keep\n' > "$TEST_ROOT/repo/ignored/artifact"
        printf 'remove\n' > "$TEST_ROOT/repo/untracked file"
        case "$test_case" in
            main-dirty|main-staged)
                printf 'keep change\n' >> "$TEST_ROOT/repo/docs/seeded.md"
                if [ "$test_case" = main-staged ]; then
                    git -C "$TEST_ROOT/repo" add docs/seeded.md
                fi ;;
            main-not-head) head="$base" ;;
            main-rewrite) swap="$head"; head="$base"; base="$swap" ;;
            main-moved|main-changed) export TEST_MUTATE="$test_case" ;;
        esac
        if printf 'HEAD %s refs/heads/main %s\n' "$head" "$base" |
            "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            [ "$test_case" = main-clean ]
            [ ! -e "$TEST_ROOT/repo/untracked file" ]
            grep -F 'untracked file' "$TEST_ROOT/output"
            [ "$(cat "$TEST_ROOT/repo/ignored/artifact")" = keep ]
        else
            case "$test_case" in
                main-dirty|main-staged)
                    grep -F 'commit or stash' "$TEST_ROOT/output"
                    grep -F 'keep change' "$TEST_ROOT/repo/docs/seeded.md"
                    [ -f "$TEST_ROOT/repo/untracked file" ] ;;
                main-not-head) grep -F 'check out the commit that you push' "$TEST_ROOT/output" ;;
                main-rewrite) grep -F 'history rewrite' "$TEST_ROOT/output" ;;
                main-moved|main-changed) grep -F 'during checks' "$TEST_ROOT/output" ;;
                *) exit 1 ;;
            esac
        fi
        ;;
    main-nested)
        setup_repo
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        mkdir -p "$TEST_ROOT/repo/container" "$TEST_ROOT/repo/ignored"
        printf 'ignored/\n' > "$TEST_ROOT/repo/.git/info/exclude"
        for path in 'nested one' container/nested-two ignored/nested; do
            git init -q "$TEST_ROOT/repo/$path"
            printf 'keep\n' > "$TEST_ROOT/repo/$path/file"
        done
        printf 'remove\n' > "$TEST_ROOT/repo/untracked"
        if printf 'HEAD %s refs/heads/main %s\n' "$head" "$head" |
            "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            exit 1
        fi
        grep -F 'move or remove the directory by hand' "$TEST_ROOT/output"
        grep -Fx 'Untracked nested repository: nested one/' "$TEST_ROOT/output"
        grep -Fx 'Untracked nested repository: container/nested-two/' "$TEST_ROOT/output"
        for path in 'nested one' container/nested-two ignored/nested; do
            [ "$(cat "$TEST_ROOT/repo/$path/file")" = keep ]
            [ -d "$TEST_ROOT/repo/$path/.git" ]
        done
        [ ! -e "$TEST_ROOT/repo/untracked" ]
        [ ! -s "$TEST_ROOT/commands" ]
        ;;
    main-merge)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        git -C "$TEST_ROOT/repo" checkout -q -b topic
        printf 'topic\n' > "$TEST_ROOT/repo/topic"
        git -C "$TEST_ROOT/repo" add topic
        git -C "$TEST_ROOT/repo" commit -q -m 'feat: add topic'
        git -C "$TEST_ROOT/repo" checkout -q main
        git -C "$TEST_ROOT/repo" merge --no-ff --no-edit topic > "$TEST_ROOT/output" 2>&1
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        if printf 'HEAD %s refs/heads/main %s\n' "$head" "$base" |
            "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            exit 1
        fi
        grep -F 'Refuse merge commits on main' "$TEST_ROOT/output"
        ;;
    subject-validator)
        setup_repo
        validator="$TEST_ROOT/repo/scripts/check-commit-subject.sh"
        "$validator" 'feat(core)!: change behavior'
        "$validator" 'docs: describe landing'
        "$validator" 'chore(deps): bump agent-client-protocol from 3.4.0 to 5.0.0 in the cargo-major group'
        "$validator" 'chore(deps)!: update dependencies'
        printf 'chore(deps): update dependencies\n' > "$TEST_ROOT/deps-msg"
        "$TEST_ROOT/repo/.githooks/commit-msg" "$TEST_ROOT/deps-msg"
        for subject in 'Merge branch main' 'feat(unknown): add' 'Fix: add' 'feat: ' \
            'feat(deps): add' 'chore(deps): '; do
            if "$validator" "$subject" > "$TEST_ROOT/output" 2>&1; then exit 1; fi
        done
        ;;
    merge-message)
        setup_repo
        git -C "$TEST_ROOT/repo" checkout -q -b topic
        printf 'topic\n' > "$TEST_ROOT/repo/topic"
        git -C "$TEST_ROOT/repo" add topic
        git -C "$TEST_ROOT/repo" commit -q -m 'feat: add topic'
        git -C "$TEST_ROOT/repo" checkout -q main
        printf 'base\n' > "$TEST_ROOT/repo/base"
        git -C "$TEST_ROOT/repo" add base
        git -C "$TEST_ROOT/repo" commit -q -m 'feat: add base'
        git -C "$TEST_ROOT/repo" config core.hooksPath .githooks
        git -C "$TEST_ROOT/repo" merge --no-edit topic > "$TEST_ROOT/output" 2>&1
        ;;
    rust-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '\n// changed\n' >> "$TEST_ROOT/repo/crates/ariadne-core/src/lib.rs"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "feat(core): change"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'cargo audit' \
            'cargo build --locked --workspace --bins' \
            'cargo clippy --workspace --all-targets -- -D warnings' \
            'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh'
        ;;
    push-isolation)
        setup_repo
        git init --bare -q "$TEST_ROOT/remote.git"
        git -C "$TEST_ROOT/repo" remote add origin "$TEST_ROOT/remote.git"
        bash "$TEST_ROOT/repo/scripts/install-githooks.sh" > "$TEST_ROOT/output" 2>&1
        git -C "$TEST_ROOT/repo" push -q -u origin main
        git -C "$TEST_ROOT/repo" worktree add -q "$TEST_ROOT/wt" -b wt-branch
        printf '\n// pushed change\n' >> "$TEST_ROOT/wt/crates/ariadne-core/src/lib.rs"
        git -C "$TEST_ROOT/wt" add crates/ariadne-core/src/lib.rs
        setup_foreign_repo
        TEST_GIT_PROBE=1 git -C "$TEST_ROOT/wt" commit -q -m "feat(core): check push isolation"
        [ "$(git -C "$TEST_ROOT/wt" branch --show-current)" = wt-branch ]
        ! git -C "$TEST_ROOT/wt" for-each-ref --format='%(refname)' refs/heads \
            | grep -Fx refs/heads/githooks-probe > /dev/null
        [ -z "$(git -C "$TEST_ROOT/wt" status --porcelain)" ]
        grep -F '// pushed change' "$TEST_ROOT/wt/crates/ariadne-core/src/lib.rs"
        caller_head="$(git -C "$TEST_ROOT/wt" rev-parse HEAD)"
        caller_branch="$(git -C "$TEST_ROOT/wt" branch --show-current)"
        caller_refs="$(git -C "$TEST_ROOT/wt" for-each-ref refs/heads)"
        caller_index="$(git -C "$TEST_ROOT/wt" write-tree)"
        caller_status="$(git -C "$TEST_ROOT/wt" status --porcelain)"
        rm -f "$TEST_ROOT/commands"
        TEST_GIT_PROBE=1 git -C "$TEST_ROOT/wt" push -q -u origin wt-branch \
            > "$TEST_ROOT/output" 2>&1
        [ "$(git -C "$TEST_ROOT/wt" rev-parse HEAD)" = "$caller_head" ]
        [ "$(git -C "$TEST_ROOT/wt" branch --show-current)" = "$caller_branch" ]
        [ "$(git -C "$TEST_ROOT/wt" for-each-ref refs/heads)" = "$caller_refs" ]
        [ "$(git -C "$TEST_ROOT/wt" write-tree)" = "$caller_index" ]
        [ "$(git -C "$TEST_ROOT/wt" status --porcelain)" = "$caller_status" ]
        grep -Fx 'cargo clippy --workspace --all-targets -- -D warnings' "$TEST_ROOT/commands"
        ;;
    push-unreachable-remote)
        setup_repo
        unreachable_sha="1111111111111111111111111111111111111111"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$unreachable_sha" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'npm ci' 'cargo audit' \
            'cargo build --locked --workspace --bins' \
            'cargo clippy --workspace --all-targets -- -D warnings' \
            'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh' \
            'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused' 'npm run check:audit' \
            'npm run lint' 'npm run typecheck' 'npm run check:unused' \
            'cargo fmt --all -- --check' 'cargo check' "$OPENSPEC_CHECK"
        ;;
    ui-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '\n// changed\n' >> "$TEST_ROOT/repo/ui/src/seeded.ts"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "feat(ui): change"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused'
        ;;
    tauri-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '\n// changed\n' >> "$TEST_ROOT/repo/ui/src-tauri/seeded.rs"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "feat(ui): change Tauri"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'cargo fmt --all -- --check' 'cargo check'
        ;;
    openspec-push|openspec-pin-push|openspec-move-push|openspec-fail)
        # A change of a spec or of the script that pins the CLI, or a file that
        # leaves openspec/, runs the validator and no other check. A failed
        # validation fails the hook.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        changed=openspec/specs/seeded/spec.md
        [ "$test_case" = openspec-pin-push ] && changed=scripts/openspec.sh
        if [ "$test_case" = openspec-move-push ]; then
            git -C "$TEST_ROOT/repo" mv "$changed" docs/moved.md
        else
            printf '\n# changed\n' >> "$TEST_ROOT/repo/$changed"
        fi
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): change"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        [ "$test_case" = openspec-fail ] && export TEST_FAIL="$OPENSPEC_CHECK"
        if printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            [ "$test_case" != openspec-fail ]
            assert_push_commands "$OPENSPEC_CHECK"
        else
            [ "$test_case" = openspec-fail ]
            grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        fi
        ;;
    openspec-outgoing)
        # The stand-in validator refuses a tree whose spec says INVALID.
        setup_repo
        spec="$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
        printf '#!/bin/sh\n! grep -r INVALID openspec\n' > "$TEST_ROOT/bin/npx"
        push_spec() {
            printf 'refs/heads/topic %s refs/heads/topic %s\n' \
                "$(git -C "$TEST_ROOT/repo" rev-parse HEAD)" \
                "$(git -C "$TEST_ROOT/repo" rev-parse "$1")" \
                | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        }
        valid="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'INVALID\n' > "$spec"
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): break the spec"
        invalid="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        # A valid working copy does not cover an invalid outgoing commit.
        printf '# fixed\n' > "$spec"
        if push_spec "$valid"; then false; fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        # An invalid working copy does not stop a valid outgoing commit.
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): fix the spec"
        printf 'INVALID\n' > "$spec"
        push_spec "$invalid"
        # An archive attribute does not hide an invalid outgoing spec.
        git -C "$TEST_ROOT/repo" checkout -q -- openspec
        mkdir "$TEST_ROOT/repo/openspec/specs/hidden"
        printf 'INVALID\n' > "$TEST_ROOT/repo/openspec/specs/hidden/spec.md"
        printf 'openspec/specs/hidden export-ignore\n' > "$TEST_ROOT/repo/.gitattributes"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): hide a spec from archives"
        if push_spec HEAD~1; then false; fi
        grep -F 'openspec/specs/hidden/spec.md:INVALID' "$TEST_ROOT/output"
        git -C "$TEST_ROOT/repo" revert --no-edit HEAD > /dev/null
        # A run by hand reads the working copy.
        printf 'INVALID\n' > "$spec"
        git -C "$TEST_ROOT/repo" update-ref refs/remotes/origin/main HEAD
        if "$TEST_ROOT/repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1; then
            false
        fi
        ;;
    openspec-refs)
        # Two refs on one commit give one validation. A ref on another commit
        # gives one more.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '# one\n' > "$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): change one"
        one="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '# two\n' > "$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): change two"
        two="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/%s %s refs/heads/%s %s\n' a "$one" a "$base" b "$one" b "$base" \
            c "$two" c "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands "$OPENSPEC_CHECK" "$OPENSPEC_CHECK"
        ;;
    openspec-attributes)
        # The stand-in validator needs the committed text. An attribute of the
        # worktree does not change what the hook reads from the commit.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'committed text\n' > "$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
        git -C "$TEST_ROOT/repo" commit -q -am "docs(specs): change"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'openspec/** working-tree-encoding=UTF-16LE\n' > "$TEST_ROOT/repo/.gitattributes"
        printf '#!/bin/sh\ngrep -x "committed text" openspec/specs/seeded/spec.md\n' \
            > "$TEST_ROOT/bin/npx"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        ;;
    openspec-mode)
        # A commit that takes the executable bit off the script fails, as in CI,
        # also when the working copy still has the bit.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        git -C "$TEST_ROOT/repo" update-index --chmod=-x scripts/openspec.sh
        git -C "$TEST_ROOT/repo" commit -q -m "chore(scripts): drop the executable bit"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        [ -x "$TEST_ROOT/repo/scripts/openspec.sh" ]
        if printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | LC_ALL=C "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            false
        fi
        grep -F 'Permission denied' "$TEST_ROOT/output"
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        ;;
    openspec-delete)
        # A commit that removes openspec/ and keeps the script fails, as in CI.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        git -C "$TEST_ROOT/repo" rm -q -r openspec
        git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): remove the tree"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '#!/bin/sh\ntest -d openspec\n' > "$TEST_ROOT/bin/npx"
        if printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            false
        fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        ;;
    openspec-link)
        # A spec that is a relative link inside openspec/ gives the linked text.
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'linked text\n' > "$TEST_ROOT/repo/openspec/shared.md"
        ln -sf ../../shared.md "$TEST_ROOT/repo/openspec/specs/seeded/spec.md"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): link a spec"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf '#!/bin/sh\ngrep -x "linked text" openspec/specs/seeded/spec.md\n' \
            > "$TEST_ROOT/bin/npx"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        ;;
    openspec-telemetry)
        # The wrapper turns the telemetry off, also where the caller has it on.
        # It needs npx alone: no openspec is on PATH.
        # shellcheck disable=SC2016
        printf '#!/bin/sh\nprintf "%%s\\n" "$OPENSPEC_TELEMETRY" "$@"\n' > "$TEST_ROOT/bin/npx"
        OPENSPEC_TELEMETRY=1 PATH="$TEST_ROOT/bin:/usr/bin:/bin" \
            "$REPO_DIR/scripts/openspec.sh" validate --all > "$TEST_ROOT/output"
        diff <(printf '%s\n' 0 --yes "@fission-ai/openspec@$OPENSPEC_VERSION" validate --all) \
            "$TEST_ROOT/output"
        ;;
    unicode-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        printf 'export const seeded = 2\n' > "$TEST_ROOT/repo/ui/src/café.ts"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "feat(ui): add a unicode file"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused'
        ;;
    all)
        setup_repo
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-push" --all > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'npm ci' 'cargo audit' \
            'cargo build --locked --workspace --bins' \
            'cargo clippy --workspace --all-targets -- -D warnings' \
            'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh' \
            'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused' 'npm run check:audit' \
            'npm run lint' 'npm run typecheck' 'npm run check:unused' \
            'cargo fmt --all -- --check' 'cargo check' "$OPENSPEC_CHECK"
        ;;
    hand-run|hand-run-unchanged)
        setup_repo
        git -C "$TEST_ROOT/repo" update-ref refs/remotes/origin/main HEAD
        if [ "$test_case" = hand-run ]; then
            printf '\n// changed\n' >> "$TEST_ROOT/repo/crates/ariadne-core/src/lib.rs"
            git -C "$TEST_ROOT/repo" commit -q -am "feat(core): change"
            printf '\n// changed\n' >> "$TEST_ROOT/repo/ui/src/seeded.ts"
            printf '# new\n' > "$TEST_ROOT/repo/docs/untracked.md"
        fi
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1
        if [ "$test_case" = hand-run ]; then
            assert_push_commands 'cargo machete .' 'cargo audit' \
                'cargo build --locked --workspace --bins' \
                'cargo clippy --workspace --all-targets -- -D warnings' \
                'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh' \
                'npm run check:audit' 'npm run lint' 'npm run typecheck' \
                'npm run check:unused'
        else
            [ ! -s "$TEST_ROOT/commands" ]
            grep -F 'No checked area changed since origin/main' "$TEST_ROOT/output"
        fi
        ;;
    hand-run-terminal)
        setup_repo
        git -C "$TEST_ROOT/repo" update-ref refs/remotes/origin/main HEAD
        printf 'fn added() {}\n' > "$TEST_ROOT/repo/ui/src-tauri/added.rs"
        rm -f "$TEST_ROOT/commands"
        python3 - <<'PYTHON'
import os
import pty
import subprocess

master, slave = pty.openpty()
try:
    root = os.environ["TEST_ROOT"]
    with open(root + "/output", "w") as output:
        subprocess.run(
            [root + "/repo/.githooks/pre-push"],
            stdin=slave, stdout=output, stderr=subprocess.STDOUT,
            timeout=10, check=True,
        )
finally:
    os.close(slave)
    os.close(master)
PYTHON
        assert_push_commands 'cargo machete .' 'cargo fmt --all -- --check' 'cargo check'
        ;;
    hand-run-untracked)
        setup_repo
        git -C "$TEST_ROOT/repo" update-ref refs/remotes/origin/main HEAD
        printf 'fn added() {}\n' > "$TEST_ROOT/repo/ui/src-tauri/added.rs"
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'cargo fmt --all -- --check' 'cargo check'
        ;;
    hand-run-without-main)
        setup_repo
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'cargo machete .' 'npm ci' 'cargo audit' \
            'cargo build --locked --workspace --bins' \
            'cargo clippy --workspace --all-targets -- -D warnings' \
            'cargo fmt --all -- --check' 'check-unused-rust' 'check-migrations.sh' \
            'npm run check:audit' 'npm run lint' 'npm run typecheck' \
            'npm run check:unused' 'npm run check:audit' \
            'npm run lint' 'npm run typecheck' 'npm run check:unused' \
            'cargo fmt --all -- --check' 'cargo check' "$OPENSPEC_CHECK"
        ;;
    full)
        setup_repo
        printf 'keep change\n' >> "$TEST_ROOT/repo/docs/seeded.md"
        printf 'keep file\n' > "$TEST_ROOT/repo/untracked"
        "$TEST_ROOT/repo/.githooks/pre-push" --full > "$TEST_ROOT/output" 2>&1
        grep -Fx 'cargo nextest run --workspace --profile ci' "$TEST_ROOT/commands"
        grep -Fx 'cargo test --doc --workspace' "$TEST_ROOT/commands"
        [ "$(grep -c '^npm test$' "$TEST_ROOT/commands")" = 2 ]
        grep -Fx 'npm run test:browser' "$TEST_ROOT/commands"
        grep -Fx 'npm run build' "$TEST_ROOT/commands"
        grep -Fx "$OPENSPEC_CHECK" "$TEST_ROOT/commands"
        [ -f "$TEST_ROOT/repo/untracked" ]
        grep -F 'keep change' "$TEST_ROOT/repo/docs/seeded.md"
        ;;
    parallel)
        setup_repo
        # The Rust area waits for the ui area to start: run one after the
        # other, it would wait out its 20 s and fail.
        export TEST_AWAIT="cargo audit=$TEST_ROOT/ui-started"
        export TEST_SIGNAL="npm run lint=$TEST_ROOT/ui-started"
        "$TEST_ROOT/repo/.githooks/pre-push" --all > "$TEST_ROOT/output" 2>&1
        grep -Fx '+ cargo check' "$TEST_ROOT/output"
        ;;
    interrupt)
        setup_repo
        export TEST_HOLD='cargo check'
        "$TEST_ROOT/repo/.githooks/pre-push" --all > "$TEST_ROOT/output" 2>&1 &
        hook=$!
        for _ in $(seq 100); do
            [ -s "$TEST_ROOT/held" ] && break
            sleep 0.1
        done
        held="$(cat "$TEST_ROOT/held")"
        kill -TERM "$hook"
        if wait "$hook"; then false; fi
        # The stopped hook stops the area it was waiting on.
        for _ in $(seq 50); do
            kill -0 "$held" 2>/dev/null || break
            sleep 0.1
        done
        if kill -0 "$held" 2>/dev/null; then
            kill "$held"
            false
        fi
        ;;
    fail)
        setup_repo
        export TEST_FAIL='cargo fmt --all -- --check'
        run_pre_commit_on crates/ariadne-core/src/lib.rs
        unset TEST_FAIL
        [ "$pre_commit_status" != 0 ]
        grep -Fx 'cargo fmt --all -- --check' "$TEST_ROOT/commands"
        grep -F 'FAILED: cargo fmt --all -- --check' "$TEST_ROOT/output"
        ;;
    tools-worktree)
        setup_tools_repo
        add_worktree
        grep -F "npx --yes @fission-ai/openspec@$OPENSPEC_VERSION init " "$TEST_ROOT/commands"
        [ "$(generation_count)" = 1 ]
        [ "$(cat "$TEST_ROOT/telemetry")" = 0 ]
        [ -f "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md" ]
        [ -f "$TEST_ROOT/wt/.claude/skills/openspec-explore/SKILL.md" ]
        [ -f "$TEST_ROOT/wt/.agents/skills/.openspec-target" ]
        assert_clean_worktree
        # Ariadne gives no session a skill under a name that OpenSpec writes.
        for skill in "$REPO_DIR"/crates/ariadne-store/skills/*; do
            case "$(basename "$skill")" in openspec*) false ;; esac
        done
        # A commit from before the hook gets no file and no message.
        rm -f "$TEST_ROOT/commands"
        git -C "$TEST_ROOT/repo" worktree add -q --detach "$TEST_ROOT/old" HEAD~1 \
            > "$TEST_ROOT/output" 2>&1
        [ "$(generation_count)" = 0 ]
        [ ! -s "$TEST_ROOT/output" ]
        [ ! -e "$TEST_ROOT/old/.agents" ]
        ;;
    tools-current)
        setup_tools_repo
        add_worktree
        checkout_again
        [ "$(generation_count)" = 0 ]
        rm "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md"
        checkout_again
        [ "$(generation_count)" = 1 ]
        [ -f "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md" ]
        # A new pin generates again and removes what the old one alone wrote.
        sed 's/^OPENSPEC_VERSION=.*/OPENSPEC_VERSION="9.9.9"/' "$TEST_ROOT/wt/scripts/openspec.sh" \
            > "$TEST_ROOT/pinned"
        cat "$TEST_ROOT/pinned" > "$TEST_ROOT/wt/scripts/openspec.sh"
        git -C "$TEST_ROOT/wt" commit -q -m "chore: pin another version" \
            -- scripts/openspec.sh
        TEST_SKILL=openspec-propose checkout_again
        grep -F 'openspec@9.9.9 init ' "$TEST_ROOT/commands"
        [ -f "$TEST_ROOT/wt/.claude/skills/openspec-propose/SKILL.md" ]
        [ ! -e "$TEST_ROOT/wt/.agents/skills/openspec-explore" ]
        [ ! -L "$TEST_ROOT/wt/.claude/skills/openspec-explore" ]
        assert_clean_worktree
        ;;
    tools-fail)
        setup_tools_repo
        export TEST_INIT_FAIL=1
        add_worktree
        [ "$(cat "$TEST_ROOT/output")" = 'OpenSpec tool files not generated. Run by hand: scripts/openspec-tools.sh' ]
        [ ! -e "$TEST_ROOT/wt/.agents" ]
        assert_clean_worktree
        # The named command shows the cause, and generates once that is gone.
        if "$TEST_ROOT/wt/scripts/openspec-tools.sh" > "$TEST_ROOT/output" 2>&1; then false; fi
        grep -F 'npx: stand-in failure' "$TEST_ROOT/output"
        unset TEST_INIT_FAIL
        "$TEST_ROOT/wt/scripts/openspec-tools.sh" > "$TEST_ROOT/output" 2>&1
        [ -f "$TEST_ROOT/wt/.claude/skills/openspec-explore/SKILL.md" ]
        ;;
    tools-tracked)
        setup_tools_repo
        mkdir -p "$TEST_ROOT/repo/.agents/skills/openspec-explore" "$TEST_ROOT/repo/.claude/skills/mine"
        printf 'committed\n' > "$TEST_ROOT/repo/.agents/skills/openspec-explore/SKILL.md"
        printf 'mine\n' > "$TEST_ROOT/repo/.claude/skills/mine/SKILL.md"
        git -C "$TEST_ROOT/repo" add -f .agents .claude
        git -C "$TEST_ROOT/repo" commit -q -m "chore: track two skills"
        add_worktree
        [ "$(cat "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md")" = committed ]
        [ "$(cat "$TEST_ROOT/wt/.claude/skills/mine/SKILL.md")" = mine ]
        assert_clean_worktree
        ;;
    tools-linked)
        # A tracked link in the way: nothing is written through it.
        for link in .agents .claude; do
            setup_tools_repo
            mkdir -p "$TEST_ROOT/repo/shared/skills/openspec-explore"
            printf 'committed\n' > "$TEST_ROOT/repo/shared/skills/openspec-explore/SKILL.md"
            ln -s shared "$TEST_ROOT/repo/$link"
            git -C "$TEST_ROOT/repo" add shared "$link"
            git -C "$TEST_ROOT/repo" commit -q -m "chore: track a link"
            add_worktree
            grep -Fx 'OpenSpec tool files not generated. Run by hand: scripts/openspec-tools.sh' \
                "$TEST_ROOT/output"
            [ "$(cat "$TEST_ROOT/wt/shared/skills/openspec-explore/SKILL.md")" = committed ]
            assert_clean_worktree
            if "$TEST_ROOT/wt/scripts/openspec-tools.sh" > "$TEST_ROOT/output" 2>&1; then false; fi
            grep -F "$link is a link" "$TEST_ROOT/output"
            rm -rf "$TEST_ROOT/repo" "$TEST_ROOT/wt"
        done
        ;;
    tools-foreign)
        # A skill that no generation wrote stays, such as a link of Ariadne.
        setup_tools_repo
        export TEST_INIT_FAIL=1
        add_worktree
        unset TEST_INIT_FAIL
        mkdir -p "$TEST_ROOT/ariadne/openspec-explore" "$TEST_ROOT/wt/.agents/skills"
        printf 'ariadne\n' > "$TEST_ROOT/ariadne/openspec-explore/SKILL.md"
        ln -s "$TEST_ROOT/ariadne/openspec-explore" "$TEST_ROOT/wt/.agents/skills/openspec-explore"
        "$TEST_ROOT/wt/scripts/openspec-tools.sh" > "$TEST_ROOT/output" 2>&1
        grep -F 'kept .agents/skills/openspec-explore' "$TEST_ROOT/output"
        "$TEST_ROOT/wt/scripts/openspec-tools.sh" > "$TEST_ROOT/output" 2>&1
        [ -L "$TEST_ROOT/wt/.agents/skills/openspec-explore" ]
        [ "$(cat "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md")" = ariadne ]
        [ -L "$TEST_ROOT/wt/.claude/skills/openspec-explore" ]
        checkout_again
        [ "$(generation_count)" = 0 ]
        ;;
    tools-replaced)
        # What takes the place of a generated path stays: a link of Ariadne,
        # and a file of the user.
        setup_tools_repo
        add_worktree
        mkdir -p "$TEST_ROOT/ariadne/openspec-explore"
        printf 'ariadne\n' > "$TEST_ROOT/ariadne/openspec-explore/SKILL.md"
        rm -r "$TEST_ROOT/wt/.agents/skills/openspec-explore"
        ln -s "$TEST_ROOT/ariadne/openspec-explore" "$TEST_ROOT/wt/.agents/skills/openspec-explore"
        refresh
        [ -L "$TEST_ROOT/wt/.agents/skills/openspec-explore" ]
        [ "$(cat "$TEST_ROOT/ariadne/openspec-explore/SKILL.md")" = ariadne ]
        rm "$TEST_ROOT/wt/.agents/skills/openspec-explore"
        checkout_again
        printf 'edited\n' > "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md"
        refresh
        [ "$(cat "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md")" = edited ]
        ;;
    tools-newly-tracked)
        # A branch that tracks a generated path: a refresh changes nothing of it,
        # as a link, and under a name in another case.
        for form in link case; do
            setup_tools_repo
            add_worktree
            rm -rf "$TEST_ROOT/wt/.agents/skills/openspec-explore"
            if [ "$form" = link ]; then
                mkdir "$TEST_ROOT/wt/shared"
                printf 'committed\n' > "$TEST_ROOT/wt/shared/SKILL.md"
                ln -s ../../shared "$TEST_ROOT/wt/.agents/skills/openspec-explore"
                git -C "$TEST_ROOT/wt" add -f shared .agents/skills/openspec-explore
                file=shared/SKILL.md
            else
                file=.agents/skills/OpenSpec-Explore/SKILL.md
                mkdir "$TEST_ROOT/wt/.agents/skills/OpenSpec-Explore"
                printf 'committed\n' > "$TEST_ROOT/wt/$file"
                git -C "$TEST_ROOT/wt" add -f "$file"
            fi
            git -C "$TEST_ROOT/wt" commit -q -m "chore: track a skill"
            refresh
            [ "$(cat "$TEST_ROOT/wt/$file")" = committed ]
            assert_clean_worktree
            # Once the branch no longer has it, the skill comes back.
            git -C "$TEST_ROOT/wt" checkout -q HEAD~1
            [ "$(cat "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md")" = generated ]
            rm -rf "$TEST_ROOT/repo" "$TEST_ROOT/wt"
        done
        ;;
    tools-stubborn)
        # A child that ignores TERM is killed before the hook returns.
        setup_tools_repo
        export TEST_INIT_STUBBORN=1 OPENSPEC_TOOLS_TIMEOUT=2
        add_worktree
        held="$(cat "$TEST_ROOT/held")"
        if kill -0 "$held" 2>/dev/null; then
            kill -KILL "$held"
            false
        fi
        assert_clean_worktree
        ;;
    tools-file-checkout)
        # A checkout of one file is no new checkout: nothing runs.
        setup_tools_repo
        export TEST_INIT_FAIL=1
        add_worktree
        printf 'change\n' >> "$TEST_ROOT/wt/docs/seeded.md"
        rm -f "$TEST_ROOT/commands"
        git -C "$TEST_ROOT/wt" checkout -- docs/seeded.md > "$TEST_ROOT/output" 2>&1
        [ "$(generation_count)" = 0 ]
        [ ! -s "$TEST_ROOT/output" ]
        ;;
    tools-case-variant)
        # A tracked skill under a name in another case, on either kind of file
        # system: the checkout stays current, and the skill comes back later.
        for dirs in .agents '.agents .claude'; do
            setup_tools_repo
            add_worktree
            rm -rf "$TEST_ROOT/wt/.agents/skills/openspec-explore" \
                "$TEST_ROOT/wt/.claude/skills/openspec-explore"
            for dir in $dirs; do
                mkdir "$TEST_ROOT/wt/$dir/skills/OpenSpec-Explore"
                printf 'committed\n' > "$TEST_ROOT/wt/$dir/skills/OpenSpec-Explore/SKILL.md"
                git -C "$TEST_ROOT/wt" add -f "$dir/skills/OpenSpec-Explore/SKILL.md"
            done
            git -C "$TEST_ROOT/wt" commit -q -m "chore: track a skill"
            refresh
            checkout_again
            [ "$(generation_count)" = 0 ]
            # No link without its skill.
            [ -z "$(find "$TEST_ROOT/wt/.claude" -type l ! -exec test -e {} \; -print)" ]
            rm -f "$TEST_ROOT/commands"
            git -C "$TEST_ROOT/wt" checkout -q HEAD~1
            [ "$(generation_count)" = 1 ]
            [ "$(cat "$TEST_ROOT/wt/.agents/skills/openspec-explore/SKILL.md")" = generated ]
            [ "$(cat "$TEST_ROOT/wt/.claude/skills/openspec-explore/SKILL.md")" = generated ]
            rm -rf "$TEST_ROOT/repo" "$TEST_ROOT/wt"
        done
        ;;
    tools-deadline)
        # A generation that hangs is stopped, with every process under it.
        setup_tools_repo
        export TEST_INIT_HOLD=1 OPENSPEC_TOOLS_TIMEOUT=2
        SECONDS=0
        add_worktree
        [ "$SECONDS" -lt 15 ]
        [ "$(cat "$TEST_ROOT/output")" = 'OpenSpec tool files not generated. Run by hand: scripts/openspec-tools.sh' ]
        held="$(cat "$TEST_ROOT/held")"
        for _ in $(seq 50); do
            kill -0 "$held" 2>/dev/null || break
            sleep 0.1
        done
        if kill -0 "$held" 2>/dev/null; then
            kill "$held"
            false
        fi
        assert_clean_worktree
        ;;
    *) exit 2 ;;
esac
printf 'PASS: %s\n' "$test_case"
