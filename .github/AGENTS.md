# .github/AGENTS.md

Conventions for changing CI and the release automation. Commit-message and
history rules live in the root [`AGENTS.md`](../AGENTS.md). The required behavior of a
release is in the
[`install-service-and-release`](../openspec/specs/install-service-and-release/spec.md)
capability.

## The workflows

- [`workflows/ci.yml`](workflows/ci.yml) — runs on every push to `main` and
  every pull request: `fmt` checks `cargo fmt` on the workspace and on
  `ui/src-tauri`; `openspec` runs `scripts/openspec.sh validate --all
  --strict` on the tree under `openspec/`; `rust` runs `cargo machete .`, `cargo audit`, `cargo build
  --locked --workspace --bins`, `cargo nextest run --workspace`, `cargo test
  --doc --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `scripts/check-unused-rust` and `scripts/check-migrations.sh`,
  on Ubuntu and macOS; `ui` runs `npm run lint`, `npm run typecheck`, `npm
  run check:unused`, `npm run check:audit`, and `npm test` under `ui/`;
  `ui-browser` runs in parallel under `ui/`, caching Playwright's browser
  binaries by OS release and `playwright-core` version and running `npm run
  test:browser`;
  `dashboard` runs the same five commands under `ui/dashboard/`, its own
  npm package; `tauri` runs `cargo check` under `ui/src-tauri` on Ubuntu and
  macOS.
- [`workflows/release-please.yml`](workflows/release-please.yml) — runs on
  every push to `main`; keeps the single pending release pull request current
  from the commits since the last tag.
- [`workflows/release.yml`](workflows/release.yml) — runs on `release:
  published` (and by hand, against a tag, for a rerun); builds `ariadne`,
  `ariadned` and Ariadne Desktop for each released target, imports the macOS
  signing certificate, signs and verifies the macOS assets, attests their
  provenance and uploads them to the release. Its `notes` job then runs
  `scripts/release-notes.sh` against the uploaded checksums files and the
  release's own current body, and writes the result back with `gh release
  edit --notes-file`, so the Release page gets install steps and an asset
  table in front of the changelog release-please wrote.
- [`dependabot.yml`](dependabot.yml) — a weekly check of five entries:
  `cargo` at the repository root, `cargo` in `ui/src-tauri` (its own
  workspace, outside the root one), `npm` in `ui/` and a separate `npm` in
  `ui/dashboard/` (each its own package, so separate pull requests), and
  `github-actions` at the root. Each entry groups its own minor and patch
  bumps into one pull request and its own major bumps into a second, so a family that moves in lockstep
  (OpenTelemetry, Tauri) lands together; security updates stay ungrouped,
  one pull request per advisory. Every commit carries the `chore(deps)`
  prefix, so release-please ignores it the same as any other `chore` commit (root
  [`AGENTS.md`](../AGENTS.md#commit-messages)) and a dependency bump alone
  never triggers a release. Dependabot only proposes; `ci.yml`'s `cargo
  audit` and `npm run check:audit` are what fail a build on an advisory, and
  that does not change here.

- [`workflows/pr-title.yml`](workflows/pr-title.yml) — runs on every pull
  request open, reopen, push and title edit through `pull_request_target`, with a read-only token.
  It disables credential persistence and checks out the base branch
  only and runs `scripts/check-commit-subject.sh` on the title, which has no
  merge-commit exemption. It is not a required status check.
- [`workflows/openspec-change.yml`](workflows/openspec-change.yml) — runs on the
  same `pull_request_target` events, with a read-only token. It checks out the
  base branch only, reads the file names of the pull request from the API, and
  runs `scripts/check-feat-change.sh`: a `feat` title, with or without a scope
  or `!`, needs a file under `openspec/changes/` that the pull request adds,
  renames, copies or edits, the archive included. A deletion alone does not
  pass. Each other type passes. It is not a required status
  check.

[`RELEASING.md`](RELEASING.md) is the human explanation of the loop these two
release workflows drive, the release token, and what to do when it expires.

## GitHub settings

[`settings/repository.json`](settings/repository.json) and
[`settings/main-ruleset.json`](settings/main-ruleset.json) are the intended
GitHub settings. `scripts/github-settings.sh apply` writes only the fields
they name, and the one ruleset named `main`; other settings and rulesets stay
as they are. `scripts/github-settings.sh verify` only reads, prints each
difference and exits 1 on one. Both take `--repo OWNER/REPO` and use the
credentials of `gh`. Nothing runs them automatically: run `apply` after you
change a file, then `verify`.

- Only squash merging is on. The squash commit subject is the PR title.
- A merged PR's remote branch is deleted. Local worktrees and branches follow
  Ariadne's own lifecycle, which this setting does not touch.
- The `main` ruleset forbids deletion, non-fast-forward updates and merge
  commits (`required_linear_history`). It has no bypass actor. Direct pushes
  stay available.
- The ruleset requires no pull request and no named status check. Instead,
  every GitHub CI check on the current PR head must pass before a PR lands.
- The `PR title` workflow reports a bad title, and runs again after an edit.
- release-please titles its PR `chore: release X.Y.Z`, so it passes the check.

## CI caches

`ci.yml` uses `Swatinem/rust-cache` for Cargo downloads and dependency build
artifacts, with separate keys for the Rust and Tauri jobs on each OS. Only
`main` saves these caches; pull requests restore them without saving private
copies that compete for the repository's cache quota.

The Rust job also runs the compiler through `sccache`, with incremental
compilation disabled and GitHub Actions as its backend. This reuses unchanged
workspace library compilations that `rust-cache` does not retain. Only `main`
writes to this cache; pull requests use `READ_ONLY`. The last step of the job
prints the cache statistics, and a `github-script` step exports the cache URL
and token that the backend reads. Binary linking and test execution still run on
every build. Tauri keeps its dependency cache without a compiler wrapper:
its only compile step is `cargo check`.

The UI caches npm's downloads through `actions/setup-node`, keyed by
`ui/package-lock.json`, and runs `npm ci` on every build. `ui-browser` also
caches `~/.cache/ms-playwright` keyed by OS release and `playwright-core`
version, running `npx playwright install-deps` on a cache hit.

## Rules

- Every check `ci.yml` runs matches a command named in
  [`crates/AGENTS.md`](../crates/AGENTS.md),
  [`ui/AGENTS.md`](../ui/AGENTS.md) or, for the OpenSpec validator,
  [`scripts/AGENTS.md`](../scripts/AGENTS.md). A step that runs something no
  such file names is either undocumented there or redundant here. The pre-push hook runs the complete host-platform set for main updates.
  Other branch pushes use scoped checks and omit slow test suites.
  Add new CI checks to the main-push hook in the same change.
- The project version changes only through `release-please-config.json` (and
  the manifest it points at): nobody edits a version field, `CHANGELOG.md` or
  a tag by hand. See [`RELEASING.md`](RELEASING.md) for what one bump touches.
- Do not change a workflow file as a side effect of a task that is not about
  CI or releasing.
- Set each `ci.yml` job's `timeout-minutes` to about twice its baseline plus
  ten minutes. A checkout, apt or npm download can stall for minutes on a
  hosted runner. GitHub reports a job that runs out of time as cancelled, not
  failed, and the error is only in the job annotation.

## Pinned tool versions

- `cargo-machete@0.9.2` in `ci.yml`, matching the version
  [`crates/AGENTS.md`](../crates/AGENTS.md) tells a contributor to install.
- `sccache` `v0.16.0` via `taiki-e/install-action` in `ci.yml`;
  a `github-script` step exports `ACTIONS_RESULTS_URL`, `ACTIONS_CACHE_URL`,
  `ACTIONS_CACHE_SERVICE_V2`, and `ACTIONS_RUNTIME_TOKEN` for GitHub's v2
  cache service, and the last step of the job prints the stats.
- `@fission-ai/openspec@2.5.0`, the OpenSpec CLI. `OPENSPEC_VERSION` in
  `scripts/openspec.sh` is the one place that sets it. The pre-push hook and the
  `openspec` job of `ci.yml` run that script. Change this line with the version.
- `googleapis/release-please-action@45996ed1f6d02564a971a2fa1b5860e934307cf7`
  (`v5.0.0`) in `release-please.yml`.
- Every action `release.yml` uses is pinned to a commit SHA, not a floating
  tag: its run is anchored to a release tag and its build provenance
  attestation must name exactly what ran. `ci.yml` uses floating tags
  (`@v5`, `@stable`) instead, since nothing there is attested.

**Known gap:** `ci.yml`'s `ui` job installs Node 26 (`actions/setup-node@v5`,
`node-version: '26'`); `release.yml`'s build job installs Node 22
(`actions/setup-node@820762786026740c76f36085b0efc47a31fe5020`,
`node-version: 22`). The two should match; nothing today keeps them in sync.

Main pushes run full checks in the pushing worktree, with HEAD at the outgoing commit.
The hook refuses tracked changes before checks and removes untracked paths with `git clean -fd`.
It prints removed paths and keeps ignored artifacts.
If untracked nested repositories remain, it names each directory and refuses the push.
Move or remove each directory by hand. The hook never forces their deletion.
It refuses the push if HEAD or tracked files change during checks.
This includes `cargo nextest run --workspace --profile ci`, doctests, both `npm test` suites, `npm run test:browser` in `ui/`, and `npm run build`.
Run the frontend build from `ui/`; it also builds the dashboard.
Include audits, lint, unused checks, Rust builds, Tauri formatting and compilation, and the OpenSpec validator.
Other branch pushes retain scoped checks. Only those pushes omit the slow test suites.
Require GitHub CI on the current PR head before GitHub squash merges.
