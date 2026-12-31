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

# A synthetic repository with one file per area, and the hooks under test
# copied in from the real repository.
setup_repo() {
    mkdir -p "$TEST_ROOT/repo"/{.githooks,scripts/tests,crates/ariadne-core/src,ui/src,ui/src-tauri,ui/dashboard,docs,openspec/specs,ui/node_modules}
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
    cp "$REPO_DIR/scripts/tests/githooks-command.sh" "$TEST_ROOT/repo/scripts/openspec.sh"
    chmod 755 "$TEST_ROOT/repo/scripts/openspec.sh"
    printf '# seeded\n' > "$TEST_ROOT/repo/openspec/specs/seeded.md"
    printf 'pub fn seeded() {}\n' > "$TEST_ROOT/repo/crates/ariadne-core/src/lib.rs"
    printf 'export const seeded = 1\n' > "$TEST_ROOT/repo/ui/src/seeded.ts"
    printf 'fn seeded() {}\n' > "$TEST_ROOT/repo/ui/src-tauri/seeded.rs"
    printf 'dashboard\n' > "$TEST_ROOT/repo/ui/dashboard/package.json"
    printf '# seeded\n' > "$TEST_ROOT/repo/docs/seeded.md"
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
        <(sed -n 's/^+ //p' "$TEST_ROOT/output" | sed 's#^scripts/##')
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
            'cargo fmt --all -- --check' 'cargo check' \
            'openspec.sh validate --all --strict'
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
            'cargo fmt --all -- --check' 'cargo check' \
            'openspec.sh validate --all --strict'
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
    openspec-push)
        setup_repo
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        # A Markdown spec, the config, and the script that pins the version.
        for path in openspec/specs/seeded.md openspec/config.yaml scripts/openspec.sh; do
            git -C "$TEST_ROOT/repo" reset -q --hard "$base"
            printf '\n# changed\n' >> "$TEST_ROOT/repo/$path"
            git -C "$TEST_ROOT/repo" add -A
            git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): change"
            head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
            rm -f "$TEST_ROOT/commands"
            printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
                | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
            assert_push_commands 'openspec.sh validate --all --strict'
        done
        # A spec that the validator refuses fails the push.
        export TEST_FAIL='openspec.sh validate --all --strict'
        if printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; then
            exit 1
        fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        ;;
    openspec-rename)
        # A spec that leaves openspec/ changes it, also where Git reports only
        # the new path of a rename.
        setup_repo
        printf 'schema: spec-driven\n' > "$TEST_ROOT/repo/openspec/config.yaml"
        git -C "$TEST_ROOT/repo" add -A
        git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): add the config"
        base="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        git -C "$TEST_ROOT/repo" update-ref refs/remotes/origin/main HEAD
        git -C "$TEST_ROOT/repo" config diff.renames true
        git -C "$TEST_ROOT/repo" mv openspec/specs/seeded.md docs/moved.md
        rm -f "$TEST_ROOT/commands"
        "$TEST_ROOT/repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'openspec.sh validate --all --strict'
        git -C "$TEST_ROOT/repo" commit -q -m "docs(specs): move a spec"
        head="$(git -C "$TEST_ROOT/repo" rev-parse HEAD)"
        rm -f "$TEST_ROOT/commands"
        printf 'refs/heads/topic %s refs/heads/topic %s\n' "$head" "$base" \
            | "$TEST_ROOT/repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        assert_push_commands 'openspec.sh validate --all --strict'
        ;;
    openspec-outgoing)
        # The validator reads the commit that the push sends, and not the
        # files of the worktree. This stand-in refuses a spec with `invalid`.
        setup_repo
        repo="$TEST_ROOT/repo"
        spec=openspec/specs/seeded.md
        cat > "$repo/scripts/openspec.sh" <<'EOF'
#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 1
! grep -q invalid openspec/specs/seeded.md
EOF
        printf 'schema: spec-driven\n' > "$repo/openspec/config.yaml"
        git -C "$repo" add -A
        git -C "$repo" commit -q -m "test: refuse an invalid spec"
        base="$(git -C "$repo" rev-parse HEAD)"
        printf 'valid\n' >> "$repo/$spec"
        git -C "$repo" commit -q -am "docs(specs): add a valid line"
        valid="$(git -C "$repo" rev-parse HEAD)"
        git -C "$repo" checkout -q -b other "$base"
        printf 'invalid\n' >> "$repo/$spec"
        git -C "$repo" commit -q -am "docs(specs): add an invalid line"
        invalid="$(git -C "$repo" rev-parse HEAD)"
        git -C "$repo" checkout -q -b empty "$base"
        git -C "$repo" rm -q -r openspec
        git -C "$repo" commit -q -m "docs(specs): remove the tree"
        empty="$(git -C "$repo" rev-parse HEAD)"
        push_line() {
            printf 'refs/heads/%s %s refs/heads/%s %s\n' "$1" "$2" "$1" "$base"
        }
        accepts() { "$repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1; }

        # Another ref is not the checked-out one: its own content decides.
        git -C "$repo" checkout -q main
        push_line main-copy "$valid" | accepts
        if push_line other "$invalid" | accepts; then exit 1; fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        # Each ref of one push is checked.
        if { push_line main-copy "$valid"; push_line other "$invalid"; } | accepts; then exit 1; fi
        # An attribute that hides a file from `git archive`, or changes it,
        # does not hide it from the check.
        printf '%s\n' "$spec export-ignore" "$spec filter=hide" > "$repo/.git/info/attributes"
        git -C "$repo" config filter.hide.smudge 'sed s/invalid/hidden/'
        if push_line other "$invalid" | accepts; then exit 1; fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"
        push_line main-copy "$valid" | accepts
        rm "$repo/.git/info/attributes"
        # A commit with no tree cannot be checked.
        if push_line empty "$empty" | accepts; then exit 1; fi
        grep -F "Refuse push: commit $empty has no OpenSpec tree to check." "$TEST_ROOT/output"
        # Uncommitted text neither fails a valid commit nor hides an invalid one.
        printf 'invalid\n' >> "$repo/$spec"
        push_line main "$valid" | sed 's#refs/heads/main#refs/heads/topic#g' | accepts
        git -C "$repo" checkout -q -f other
        printf 'valid\n' > "$repo/$spec"
        if push_line other "$invalid" | accepts; then exit 1; fi
        # A hand run checks the worktree.
        git -C "$repo" update-ref refs/remotes/origin/main "$base"
        "$repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1
        printf 'invalid\n' >> "$repo/$spec"
        if "$repo/.githooks/pre-push" < /dev/null > "$TEST_ROOT/output" 2>&1; then exit 1; fi
        ;;
    openspec-copy)
        # The copy of a pushed commit has the files of that commit: no more, no
        # less. This stand-in refuses a spec with `invalid`, by its real path.
        setup_repo
        repo="$TEST_ROOT/repo"
        cat > "$repo/scripts/openspec.sh" <<'EOF'
#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 1
printf 'checked\n' >> "$TEST_ROOT/checked"
! grep -q invalid openspec/specs/*/spec.md
EOF
        mkdir "$repo/openspec/specs/one"
        printf 'valid\n' > "$repo/openspec/specs/one/spec.md"
        printf 'invalid\n' > "$repo/docs/incomplete.md"
        git -C "$repo" add -A
        git -C "$repo" commit -q -m "test: refuse an invalid spec"
        base="$(git -C "$repo" rev-parse HEAD)"
        # Commit the worktree as a branch, and go back to the base.
        commit_as() {
            git -C "$repo" checkout -q -b "$1"
            git -C "$repo" add -A
            git -C "$repo" commit -q -m "docs(specs): add $1"
            git -C "$repo" checkout -q main
        }
        push_refs() {
            local name="$1" ref
            shift
            rm -f "$TEST_ROOT/checked"
            for ref in "$@"; do
                printf 'refs/heads/%s %s refs/heads/%s %s\n' \
                    "$name" "$(git -C "$repo" rev-parse "$name")" "$ref" "$base"
            done | "$repo/.githooks/pre-push" origin > "$TEST_ROOT/output" 2>&1
        }

        # A name that ends in a space, or has a line break, is its own file.
        printf 'invalid\n' > "$repo/openspec/specs/one/spec.md"
        printf 'valid\n' > "$repo/openspec/specs/one/spec.md "
        printf 'valid\n' > "$repo/openspec/specs/one/spec.md"$'\n'
        commit_as names
        if push_refs names a; then exit 1; fi
        grep -F 'FAILED: scripts/openspec.sh validate --all --strict' "$TEST_ROOT/output"

        # A link inside openspec/ is followed, and one commit is checked once,
        # also where many refs send it.
        mkdir "$repo/openspec/specs/two"
        ln -s ../one/spec.md "$repo/openspec/specs/two/spec.md"
        commit_as inside
        push_refs inside a b
        [ "$(grep -c checked "$TEST_ROOT/checked")" = 1 ]

        # A link to a file that is not in the copy is refused, by name: a
        # tracked file elsewhere, a file of this machine, and no file.
        for target in ../../../docs/incomplete.md "$repo/docs/incomplete.md" absent.md; do
            mkdir "$repo/openspec/specs/two"
            ln -s "$target" "$repo/openspec/specs/two/spec.md"
            git -C "$repo" branch -q -D outside 2> /dev/null || true
            commit_as outside
            if push_refs outside a; then exit 1; fi
            grep -F 'openspec/specs/two/spec.md is a link that leads out of' "$TEST_ROOT/output"
            [ ! -e "$TEST_ROOT/checked" ]
        done
        ;;
    openspec-commit)
        setup_repo
        run_pre_commit_on openspec/specs/seeded.md
        [ "$pre_commit_status" = 0 ]
        [ ! -s "$TEST_ROOT/commands" ]
        ;;
    openspec-command)
        # The real script, on a host that has Node and no OpenSpec install.
        # The stand-in npx records the telemetry switches it receives.
        cat > "$TEST_ROOT/bin/npx" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$OPENSPEC_TELEMETRY" "$DO_NOT_TRACK" "$PWD" "$*" > "$TEST_ROOT/npx"
EOF
        ln -s "$(command -v bash)" "$TEST_ROOT/bin/bash"
        ln -s "$(command -v dirname)" "$TEST_ROOT/bin/dirname"
        (cd "$TEST_ROOT" && PATH="$TEST_ROOT/bin" OPENSPEC_TELEMETRY=1 DO_NOT_TRACK=0 \
            "$REPO_DIR/scripts/openspec.sh" validate --all --strict) > "$TEST_ROOT/output" 2>&1
        [ "$(sed -n 1p "$TEST_ROOT/npx")" = 0 ]
        [ "$(sed -n 2p "$TEST_ROOT/npx")" = 1 ]
        [ "$(sed -n 3p "$TEST_ROOT/npx")" = "$REPO_DIR" ]
        # An exact version: no range, no tag.
        sed -n 4p "$TEST_ROOT/npx" |
            grep -Ex -- '--yes --prefer-offline @fission-ai/openspec@[0-9]+\.[0-9]+\.[0-9]+ validate --all --strict'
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
            'cargo fmt --all -- --check' 'cargo check' \
            'openspec.sh validate --all --strict'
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
            'cargo fmt --all -- --check' 'cargo check' \
            'openspec.sh validate --all --strict'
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
    *) exit 2 ;;
esac
printf 'PASS: %s\n' "$test_case"
