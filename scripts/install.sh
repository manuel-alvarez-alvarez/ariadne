#!/usr/bin/env bash
# Ariadne installer: installs the binaries, registers the daemon as a user
# service (launchd on macOS, systemd --user on Linux), installs bash/zsh
# completions, installs the "Ariadne Desktop" app - registering it with
# GNOME on Linux.
#
# The binaries and the app come from a GitHub release by default, and from a
# local build with --build-from-source. Release assets are signed with a
# self-signed certificate, not notarized; what they carry is a build
# provenance attestation, so every downloaded file is checked with
# `gh attestation verify` before anything is installed - which makes the
# GitHub CLI a hard requirement of the default flow - and the macOS quarantine
# attribute is cleared from what we install.
#
# On macOS, a --build-from-source run also signs ariadne, ariadned and the
# "Ariadne Desktop" app with the self-signed "Ariadne Code Signing" identity,
# when scripts/make-signing-cert.sh has put one in the login keychain - the
# same certificate the release workflow signs with, read from its own three
# repository secrets. A checkout without that identity still builds, unsigned.
#
# Idempotent: safe to re-run after upgrades or config changes; every step
# replaces what a previous run installed. What was installed where is
# recorded in ~/.ariadne/install.env, which uninstall.sh reads.
#
# Output is a numbered step list; noisy subcommands (cargo, npm, launchctl,
# systemctl) go to ~/.ariadne/install.log and are only shown when a step fails.
#
# The options are in usage() below, which is what --help prints; they are not
# repeated here so the two cannot drift apart.
set -euo pipefail

REPO_DIR="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=scripts/lib.sh
. "$REPO_DIR/scripts/lib.sh"

usage() {
    cat <<'EOF'
Ariadne installer - installs ariadne + ariadned from a verified GitHub release.

Usage: scripts/install.sh [options]

  --build-from-source, --build
                     compile with cargo/npm instead of downloading a release
  --version vX.Y.Z   release to install (default: the latest one); download
                     mode only
  --prefix DIR       install binaries into DIR (default: ~/.local/bin)
  --no-service       skip daemon service registration (launchd / systemd --user)
  --no-completions   skip shell completion installation
  --no-ui            skip installing the "Ariadne Desktop" app
  --verbose          stream subcommand output instead of capturing it
  --quiet            print errors and the final summary only
  --dry-run          print the steps that would run, change nothing
  --yes, -y          non-interactive: skip anything that would ask
  --help, -h         show this help

Downloaded assets are verified with `gh attestation verify` against the
release repository (the checkout's origin remote), so the GitHub CLI must be
installed and logged in; --build-from-source needs neither.

Environment: PREFIX, ARIADNE_HOME, NO_COLOR.
EOF
}

PREFIX="${PREFIX:-$HOME/.local/bin}"
BUILD_FROM_SOURCE=0
RELEASE_TAG=""
WITH_SERVICE=1
WITH_COMPLETIONS=1
WITH_UI=1
while [ $# -gt 0 ]; do
    if ui_common_flag "$1"; then shift; continue; fi
    case "$1" in
        --build-from-source|--build) BUILD_FROM_SOURCE=1; shift ;;
        --version) RELEASE_TAG="$2"; shift 2 ;;
        --prefix) PREFIX="$2"; shift 2 ;;
        --no-service) WITH_SERVICE=0; shift ;;
        --no-completions) WITH_COMPLETIONS=0; shift ;;
        --no-ui) WITH_UI=0; shift ;;
        --help|-h) usage; exit 0 ;;
        *) echo "unknown option: $1" >&2; echo >&2; usage >&2; exit 2 ;;
    esac
done
if [ "$BUILD_FROM_SOURCE" = 1 ] && [ -n "$RELEASE_TAG" ]; then
    echo "--version names a published release; it cannot be combined with --build-from-source" >&2
    exit 2
fi
# Releases are tagged v<semver>; take the bare version too.
case "$RELEASE_TAG" in
    [0-9]*) RELEASE_TAG="v$RELEASE_TAG" ;;
esac
ui_init
trap 'ui_on_err $?' ERR

# Where everything goes, and the names the manifest records them under.
ui_locations
LOG_FILE="$ARIADNE_HOME/install.log"
APP_NAME="Ariadne Desktop"
APP_SRC_DIR="$REPO_DIR/ui"
# Where cargo writes, which is not always where the manifest sits: a
# CARGO_TARGET_DIR in the environment redirects every build, the workspace's
# and the app's alike. Read it here, or a build that went elsewhere would
# leave the install copying whatever stale binaries the default path holds.
APP_TARGET_DIR="${CARGO_TARGET_DIR:-$APP_SRC_DIR/src-tauri/target}/release"

# Download-mode state; all empty when building from source.
TARGET=""          # the release target triple this machine runs
BIN_ASSET=""       # the tarball with ariadne + ariadned
APP_ASSET=""       # the desktop archive (.app.tar.gz on macOS, .tar.gz on Linux)
RELEASE_REPO=""    # owner/repo the release and its attestations come from
RESOLVED_TAG=""    # the tag actually installed, once gh has told us
STAGE_DIR=""       # scratch directory the assets are downloaded into

# Only a label for the step title and the summary; an OS with no service of
# ours still gets everything before that step, and fails inside it.
SERVICE_DESC=""
if [ "$WITH_SERVICE" = 1 ]; then
    SERVICE_DESC="$(ui_service_desc "unsupported on $OS")"
fi

# Only on Darwin, and only for a local build: a release asset is signed by
# the other task's CI workflow, but a build fresh off this checkout has no
# signature until this gives it one. Absent the identity, a contributor
# still gets a complete, unsigned build - scripts/make-signing-cert.sh adds
# it once, to every local build after.
SIGNING_IDENTITY=""
if [ "$OS" = Darwin ] && [ "$BUILD_FROM_SOURCE" = 1 ] \
    && security find-identity -v -p codesigning 2>/dev/null | grep -q '"Ariadne Code Signing"'; then
    SIGNING_IDENTITY="Ariadne Code Signing"
fi

# npm, run from ui/: the Tauri CLI resolves src-tauri/ relative to the cwd.
app_npm() {
    ( cd "$APP_SRC_DIR" && run_logged npm "$@" )
}

# npm, run from ui/dashboard/: its own package, which ui/'s build compiles.
dashboard_npm() {
    ( cd "$APP_SRC_DIR/dashboard" && run_logged npm "$@" )
}

# --- release downloads ---------------------------------------------------------

# The target triple naming the release assets for this machine. Only the four
# triples the release workflow builds exist; anything else has to be compiled.
detect_target() {
    case "$OS/$(uname -m)" in
        Darwin/arm64|Darwin/aarch64) TARGET="aarch64-apple-darwin" ;;
        Darwin/x86_64) TARGET="x86_64-apple-darwin" ;;
        Linux/x86_64|Linux/amd64) TARGET="x86_64-unknown-linux-gnu" ;;
        Linux/aarch64|Linux/arm64) TARGET="aarch64-unknown-linux-gnu" ;;
        *) ui_die "no release is published for $OS $(uname -m) - re-run with --build-from-source" ;;
    esac
}

# gh is not a convenience here: it is what verifies the attestations, and an
# unverified install is not on offer.
require_gh() {
    command -v gh > /dev/null 2>&1 \
        || ui_die "the GitHub CLI (gh) is required to install a release - install it from https://cli.github.com, or re-run with --build-from-source"
    run_logged gh auth status \
        || ui_die "gh is not logged in - run 'gh auth login', or re-run with --build-from-source"
    require_attestation_verifier
}

# `--source-ref` arrived in gh 2.68.0. Release consumers need both it and the
# signer-workflow check, and 2.102.0 fixes their earlier partial-match bugs.
require_attestation_verifier() {
    local help version major minor patch IFS
    help="$(gh attestation verify --help 2>&1)" \
        || ui_die "gh 2.102.0 or later is required for attestation verification"
    case "$help" in
        *--signer-workflow*--source-ref*) ;;
        *) ui_die "gh 2.102.0 or later is required for attestation verification (--signer-workflow and --source-ref)" ;;
    esac
    version="$(gh --version 2>/dev/null | awk 'NR == 1 { print $3 }')"
    case "$version" in
        [0-9]*.[0-9]*.[0-9]*) ;;
        *) ui_die "gh 2.102.0 or later is required for attestation verification" ;;
    esac
    IFS=.
    read -r major minor patch <<EOF
$version
EOF
    if [ -z "$patch" ] || [ "$major" -lt 2 ] \
        || { [ "$major" -eq 2 ] && [ "$minor" -lt 102 ]; }; then
        ui_die "gh 2.102.0 or later is required for attestation verification (found $version)"
    fi
}

# owner/repo for `gh release download` and `gh attestation verify`, read off
# the checkout the installer was run from. Handles the https, ssh and scp-like
# forms of a remote URL.
resolve_release_repo() {
    local url owner name
    url="$(git -C "$REPO_DIR" remote get-url origin 2>/dev/null)" || url=""
    [ -n "$url" ] \
        || ui_die "no 'origin' remote in $(ui_tilde "$REPO_DIR") to take the release repository from - re-run with --build-from-source"
    url="${url%.git}"
    url="${url%/}"
    name="${url##*/}"
    owner="${url%/*}"
    owner="${owner##*[:/]}"
    if [ -z "$owner" ] || [ -z "$name" ] || [ "$owner" = "$url" ]; then
        ui_die "could not read owner/repo out of the origin remote ($url) - re-run with --build-from-source"
    fi
    RELEASE_REPO="$owner/$name"
}

# Release assets are signed with a self-signed certificate, not notarized,
# and arrive over the network, so macOS parks a com.apple.quarantine
# attribute on them; Gatekeeper then refuses to run what we installed, since
# a self-signed signature is not enough to clear it - only notarization is.
# Nothing to clear elsewhere, or when it is already absent.
clear_quarantine() {
    [ "$OS" = Darwin ] || return 0
    local path
    for path in "$@"; do
        xattr -r -d com.apple.quarantine "$path" > /dev/null 2>&1 || true
    done
    return 0
}

# Put a built or downloaded desktop bundle in place, setting APP_PATH to where
# it landed: the .app in /Applications on macOS, the plain binary
# as $PREFIX/ariadne-desktop on Linux.
install_app_bundle() {
    local bundle="$1"
    case "$OS" in
        Darwin)
            # /Applications is writable by admin users; anyone else gets
            # the per-user one, which Finder and Spotlight treat the same.
            APP_INSTALL_DIR="/Applications"
            [ -w "$APP_INSTALL_DIR" ] || APP_INSTALL_DIR="$HOME/Applications"
            mkdir -p "$APP_INSTALL_DIR"
            # The Tauri bundle remains named "Ariadne Desktop.app", but the
            # installed application has a fixed safe name for uninstalling.
            APP_PATH="$APP_INSTALL_DIR/Ariadne.app"
            rm -rf "$APP_PATH"
            # ditto, not cp: it is what copies a bundle whole, extended
            # attributes and code signature included.
            ditto "$bundle" "$APP_PATH"
            ;;
        Linux)
            mkdir -p "$PREFIX"
            APP_PATH="$PREFIX/ariadne-desktop"
            install -m 755 "$bundle" "$APP_PATH"
            ;;
        *)
            ui_die "unsupported OS for the desktop app: $OS (use --no-ui)"
            ;;
    esac
}

# A successful install replaces the old product name with the fixed current
# one. The value was checked against the two known legacy locations before any
# install step began, so this cleanup cannot follow a manifest path elsewhere.
remove_legacy_desktop_app() {
    [ "$OS" = Darwin ] || return 0
    case "$OLD_APP" in
        /Applications/Ariadne\ Desktop.app|"$HOME/Applications/Ariadne Desktop.app") ;;
        *) return 0 ;;
    esac
    [ "$OLD_APP" = "$APP_PATH" ] || [ ! -d "$OLD_APP" ] || rm -rf "$OLD_APP"
}

# The Linux binary uses the host's WebKitGTK. User PATHs may omit sbin.
has_webkitgtk() {
    local ldconfig_bin
    ldconfig_bin="$(command -v ldconfig)" || ldconfig_bin="/sbin/ldconfig"
    "$ldconfig_bin" -p 2>/dev/null | grep -F 'libwebkit2gtk-4.1.so.0 ' > /dev/null
}

# The "<width>x<height>" a PNG's own header reports, for picking its hicolor
# theme subdirectory. Falls back to 256x256 when it cannot be read.
icon_size() {
    local dims
    # `file` missing entirely is as harmless as it not recognizing the image:
    # either way this falls back to the default size, not to a dead install.
    dims="$(file -b "$1" 2>/dev/null | sed -n 's/.*, \([0-9][0-9]*\) x \([0-9][0-9]*\).*/\1x\2/p')" || true
    printf '%s' "${dims:-256x256}"
}

# Registers "Ariadne Desktop" with GNOME (and anything else reading the
# freedesktop menu/icon specs): a .desktop entry pointing at $APP_PATH, plus
# $1 installed as its icon under the hicolor theme. $1 may be empty or
# missing - the entry still works, just with no icon. Sets ARIADNE_DESKTOP_ICON
# to where the icon landed, or "" if none was installed.
#
# StartupWMClass is what ties the running window back to this entry, and
# without it the icon is right in the app grid - which reads the entry - and a
# generic cog in the dash, which has only the window to go on. GTK takes the
# window's class from the program name, which for us is the basename of the
# installed app, so that is what the shell will be looking up. The app also
# tells GTK its own id (`enableGTKAppId` in ui/src-tauri/tauri.conf.json),
# which matches this file by name on Wayland; the two cover the sessions
# between them.
install_desktop_entry() {
    local icon_src="$1" size wm_class
    wm_class="$(basename "$APP_PATH")"
    mkdir -p "$(dirname "$ARIADNE_DESKTOP_ENTRY")"
    cat > "$ARIADNE_DESKTOP_ENTRY" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=$APP_NAME
Comment=A docker-style orchestrator for AI coding agents
Exec="$APP_PATH" %U
Icon=$ARIADNE_DESKTOP_ID
Terminal=false
Categories=Development;
StartupWMClass=$wm_class
EOF

    ARIADNE_DESKTOP_ICON=""
    if [ -n "$icon_src" ] && [ -f "$icon_src" ]; then
        size="$(icon_size "$icon_src")"
        ARIADNE_DESKTOP_ICON="$ARIADNE_ICON_BASE/$size/apps/$ARIADNE_DESKTOP_ID.png"
        mkdir -p "$(dirname "$ARIADNE_DESKTOP_ICON")"
        cp "$icon_src" "$ARIADNE_DESKTOP_ICON"
    fi

    # Neither tool is required; GNOME picks new entries and icons up on its
    # own eventually, these just make it immediate. Missing or failing is
    # never a reason to fail the install.
    if command -v update-desktop-database > /dev/null 2>&1; then
        run_logged update-desktop-database "$(dirname "$ARIADNE_DESKTOP_ENTRY")" || true
    fi
    if command -v gtk-update-icon-cache > /dev/null 2>&1; then
        run_logged gtk-update-icon-cache -f -t "$ARIADNE_ICON_BASE" || true
    fi
}

# What is being installed and where it comes from, for the plan, the header
# and the summary. Deciding the target now keeps an unsupported machine from
# getting as far as a plan it could never carry out.
RELEASE_DESC=""
SOURCE_DESC="repo    $REPO_DIR"
if [ "$BUILD_FROM_SOURCE" = 0 ]; then
    detect_target
    BIN_ASSET="ariadne-$TARGET.tar.gz"
    case "$OS" in
        Darwin) APP_ASSET="ariadne-desktop-$TARGET.app.tar.gz" ;;
        *) APP_ASSET="ariadne-desktop-$TARGET.tar.gz" ;;
    esac
    if [ -n "$RELEASE_TAG" ]; then
        RELEASE_DESC="release $RELEASE_TAG"
    else
        RELEASE_DESC="the latest release"
    fi
    SOURCE_DESC="release ${RELEASE_TAG:-latest} ($TARGET)"
fi

# --- the plan ------------------------------------------------------------------
# One plan_add per step, in execution order; the step count adapts to the flags.
if [ "$BUILD_FROM_SOURCE" = 1 ]; then
    plan_add "Building release binaries"
else
    plan_add "Downloading $RELEASE_DESC for $TARGET"
    plan_add "Verifying the build provenance (gh attestation verify)"
fi
plan_add "Stopping any running daemon"
plan_add "Installing binaries $UI_ARROW $(ui_tilde "$PREFIX")"
if [ "$WITH_UI" = 1 ]; then
    if [ "$BUILD_FROM_SOURCE" = 1 ]; then
        plan_add "Building and installing $APP_NAME"
    else
        plan_add "Installing $APP_NAME"
    fi
    [ "$OS" = Linux ] && plan_add "Registering $APP_NAME with GNOME"
fi
[ "$WITH_COMPLETIONS" = 1 ] && plan_add "Registering shell completions"
if [ "$WITH_SERVICE" = 1 ]; then
    plan_add "Registering the daemon service ($SERVICE_DESC)"
    plan_add "Waiting for the daemon"
fi
plan_add "Writing the install manifest $UI_ARROW $(ui_tilde "$ARIADNE_MANIFEST")"
plan_add "Checking the installation (ariadne doctor)"
ui_start

ui_header "Ariadne installer" \
    "$SOURCE_DESC" \
    "prefix  $(ui_tilde "$PREFIX")" \
    "log     $(ui_tilde "$LOG_FILE")"

if [ "$UI_DRY_RUN" = 1 ]; then
    plan_print
    exit 0
fi

ui_log_init "$LOG_FILE"

# Check before downloading the app too: a missing runtime must not stop the
# CLI, daemon or completions from installing when no desktop asset is needed.
APP_SKIP_REASON=""
SESSION_SKIP=0
if [ "$WITH_UI" = 1 ]; then
    case "$OS" in
        Linux)
            if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
                APP_SKIP_REASON="no graphical session (DISPLAY and WAYLAND_DISPLAY are empty)"
            fi
            ;;
        Darwin)
            if [ -n "${SSH_CONNECTION:-}${SSH_CLIENT:-}${SSH_TTY:-}" ]; then
                APP_SKIP_REASON="SSH session has no local graphical access"
            elif [ "$(stat -f %u /dev/console)" != "$(id -u)" ]; then
                APP_SKIP_REASON="current user has no graphical login"
            fi
            ;;
    esac
    [ -z "$APP_SKIP_REASON" ] || SESSION_SKIP=1
fi
if [ "$WITH_UI" = 1 ] && [ -z "$APP_SKIP_REASON" ] && [ "$OS" = Linux ] && ! has_webkitgtk; then
    APP_SKIP_REASON="libwebkit2gtk-4.1.so.0 not found"
fi

# --- previous install ---------------------------------------------------------
OLD_APP=""
OLD_DESKTOP_ICON=""
if ui_read_install_manifest "$ARIADNE_MANIFEST"; then
    [ -z "$MANIFEST_PREFIX" ] || [ "$MANIFEST_PREFIX" = "$PREFIX" ] \
        || ui_die "refusing to change an installed prefix; uninstall before changing --prefix"
    # A manifest is untrusted input. The old prefix is never removed during an
    # install because it cannot prove which binaries it owns. The old app and
    # icon have installer-defined paths, so they are safe after validation.
    if [ -n "$MANIFEST_APP" ] \
        && ui_manifest_path_is_expected ARIADNE_APP "$MANIFEST_APP" "$PREFIX"; then
        OLD_APP="$MANIFEST_APP"
    fi
    if [ -n "$MANIFEST_DESKTOP_ICON" ] \
        && ui_manifest_path_is_expected ARIADNE_DESKTOP_ICON "$MANIFEST_DESKTOP_ICON" "$PREFIX"; then
        OLD_DESKTOP_ICON="$MANIFEST_DESKTOP_ICON"
    fi
fi

# --- build, or download and verify ---------------------------------------------
# Where the binaries to install come from: the release build in this checkout,
# or the assets unpacked out of the staging directory.
BIN_SRC_DIR="${CARGO_TARGET_DIR:-$REPO_DIR/target}/release"
if [ "$BUILD_FROM_SOURCE" = 1 ]; then
    step_begin
    run_logged cargo build --release --manifest-path "$REPO_DIR/Cargo.toml" \
        || ui_die "cargo build failed"
    if [ -n "$SIGNING_IDENTITY" ]; then
        run_logged codesign --force --options runtime -s "$SIGNING_IDENTITY" \
            "$BIN_SRC_DIR/ariadne" "$BIN_SRC_DIR/ariadned" \
            || ui_die "codesign failed on the binaries"
        step_ok "signed with $SIGNING_IDENTITY"
    elif [ "$OS" = Darwin ]; then
        step_ok "not signed - no \"Ariadne Code Signing\" identity; scripts/make-signing-cert.sh adds one"
    else
        step_ok
    fi
else
    step_begin
    require_gh
    resolve_release_repo
    # Ask which tag is being installed before downloading anything: with no
    # --version that is whatever gh calls the latest release, and the step
    # note, the summary and the error messages all want its name.
    if [ -n "$RELEASE_TAG" ]; then
        RESOLVED_TAG="$(gh release view "$RELEASE_TAG" --repo "$RELEASE_REPO" \
            --json tagName --jq .tagName 2>> "$LOG_FILE")" \
            || ui_die "no release $RELEASE_TAG in $RELEASE_REPO"
    else
        RESOLVED_TAG="$(gh release view --repo "$RELEASE_REPO" \
            --json tagName --jq .tagName 2>> "$LOG_FILE")" \
            || ui_die "$RELEASE_REPO has no published release yet - use --build-from-source"
    fi

    STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/ariadne-install.XXXXXX")"
    trap 'rm -rf "$STAGE_DIR"' EXIT
    BIN_SRC_DIR="$STAGE_DIR"
    run_logged gh release download "$RESOLVED_TAG" --repo "$RELEASE_REPO" \
        --dir "$STAGE_DIR" --pattern "$BIN_ASSET" \
        || ui_die "$RESOLVED_TAG has no $BIN_ASSET - use --build-from-source"
    if [ "$WITH_UI" = 1 ] && [ -z "$APP_SKIP_REASON" ]; then
        run_logged gh release download "$RESOLVED_TAG" --repo "$RELEASE_REPO" \
            --dir "$STAGE_DIR" --pattern "$APP_ASSET" \
            || ui_die "$RESOLVED_TAG has no $APP_ASSET (--no-ui installs the CLI and daemon only)"
    fi
    step_ok "$RESOLVED_TAG"

    # Nothing downloaded is touched until GitHub has confirmed it was built by
    # this repository's release workflow, from this exact tag.
    step_begin
    for _asset in "$STAGE_DIR"/*; do
        run_logged gh attestation verify "$_asset" --repo "$RELEASE_REPO" \
            --signer-workflow "$RELEASE_REPO/.github/workflows/release.yml" \
            --source-ref "refs/tags/$RESOLVED_TAG" \
            || ui_die "$(basename "$_asset") failed attestation verification - nothing was installed"
    done
    step_ok "$RELEASE_REPO"
fi

# --- stop whatever is currently running ------------------------------------------
# The service stays registered: this only frees the binaries to be replaced.
# ui_stop_daemon already waits for launchd (or the killed pid) to clear.
step_begin
ui_stop_daemon ""
step_ok

# --- binaries --------------------------------------------------------------------
step_begin
if [ "$BUILD_FROM_SOURCE" = 0 ]; then
    # Both binaries sit at the root of the tarball.
    run_logged tar -xzf "$STAGE_DIR/$BIN_ASSET" -C "$STAGE_DIR" \
        || ui_die "could not unpack $BIN_ASSET"
    clear_quarantine "$STAGE_DIR/ariadne" "$STAGE_DIR/ariadned"
fi
mkdir -p "$PREFIX"
install -m 755 "$BIN_SRC_DIR/ariadne" "$PREFIX/ariadne"
install -m 755 "$BIN_SRC_DIR/ariadned" "$PREFIX/ariadned"
[ "$BUILD_FROM_SOURCE" = 1 ] || clear_quarantine "$PREFIX/ariadne" "$PREFIX/ariadned"
step_ok

# --- desktop app --------------------------------------------------------------------
# Downloaded, the app is one more verified asset and installs like the
# binaries. Built, it is optional and best-effort: the Tauri app in ui/ needs
# a Node toolchain, and a machine without one still deserves a complete
# install. The Tauri CLI itself comes from ui/'s devDependencies, so npm is
# the only thing we ask for.
APP_PATH=""
APP_STATE="not installed (--no-ui)"
ARIADNE_DESKTOP_ICON=""
if [ -n "$APP_SKIP_REASON" ]; then
    step_begin
    APP_STATE="skipped - $APP_SKIP_REASON"
    if [ "$SESSION_SKIP" = 1 ]; then
        step_skip "$APP_SKIP_REASON"
    else
        step_skip "$APP_SKIP_REASON - install with apt install libwebkit2gtk-4.1-0, dnf install webkit2gtk4.1, or pacman -S webkit2gtk-4.1; re-run the installer"
    fi
elif [ "$WITH_UI" = 1 ] && [ "$BUILD_FROM_SOURCE" = 0 ]; then
    step_begin
    case "$OS" in
        Darwin)
            # --mac-metadata: the archive carries the bundle's extended
            # attributes and symlinks, and the .app needs them to stay loadable.
            run_logged tar --mac-metadata -xzf "$STAGE_DIR/$APP_ASSET" -C "$STAGE_DIR" \
                || ui_die "could not unpack $APP_ASSET"
            APP_BUNDLE="$STAGE_DIR/$APP_NAME.app"
            [ -d "$APP_BUNDLE" ] || ui_die "$APP_ASSET holds no $APP_NAME.app"
            ;;
        # Any other OS died in detect_target long before this; install_app_bundle
        # is the one place that refuses it, here and in the build branch below.
        *)
            run_logged tar -xzf "$STAGE_DIR/$APP_ASSET" -C "$STAGE_DIR" \
                || ui_die "could not unpack $APP_ASSET"
            APP_BUNDLE="$STAGE_DIR/ariadne-desktop"
            [ -f "$APP_BUNDLE" ] || ui_die "$APP_ASSET holds no ariadne-desktop"
            ;;
    esac
    install_app_bundle "$APP_BUNDLE"
    remove_legacy_desktop_app
    clear_quarantine "$APP_PATH"
    APP_STATE="$(ui_tilde "$APP_PATH")"
    step_ok "$(ui_tilde "$APP_PATH")"
elif [ "$WITH_UI" = 1 ]; then
    step_begin
    if ! command -v npm > /dev/null 2>&1; then
        APP_STATE="skipped - npm not found"
        step_skip "npm not found - skipping $APP_NAME; install Node and re-run"
    elif [ ! -f "$APP_SRC_DIR/package.json" ]; then
        APP_STATE="skipped - no ui/ in this checkout"
        step_skip "no $(ui_tilde "$APP_SRC_DIR/package.json") - skipping $APP_NAME"
    else
        # ci is reproducible but demands a lockfile in sync with package.json;
        # a stale or missing one is no reason to fail the whole install.
        app_npm ci || app_npm install \
            || ui_die "npm install in ui/ failed (--no-ui skips the app)"
        # ui/dashboard is a package of its own, and the build below compiles it.
        if [ -f "$APP_SRC_DIR/dashboard/package.json" ]; then
            dashboard_npm ci || dashboard_npm install \
                || ui_die "npm install in ui/dashboard failed (--no-ui skips the app)"
        fi
        # On macOS only the .app is installed, so skip the dmg, as the release
        # does: its Finder step leaves the image busy and the unmount fails
        # about half the time on macOS 26.
        case "$OS" in
            Darwin)
                # Tauri signs the .app itself when it finds this identity in
                # its environment; absent, it bundles unsigned as before.
                if [ -n "$SIGNING_IDENTITY" ]; then
                    APPLE_SIGNING_IDENTITY="$SIGNING_IDENTITY" app_npm run tauri build -- --bundles app
                else
                    app_npm run tauri build -- --bundles app
                fi
                ;;
            Linux) app_npm run tauri build -- --no-bundle ;;
            *) app_npm run tauri build ;;
        esac || ui_die "npm run tauri build failed (--no-ui skips the app)"

        case "$OS" in
            Darwin)
                APP_BUNDLE="$APP_TARGET_DIR/bundle/macos/$APP_NAME.app"
                [ -d "$APP_BUNDLE" ] || ui_die "the build produced no $APP_NAME.app"
                ;;
            Linux)
                # The plain binary, named after the crate - or after
                # productName, depending on the Tauri version, so try both.
                APP_BUNDLE=""
                for _candidate in "$APP_TARGET_DIR/ariadne-ui" \
                                  "$APP_TARGET_DIR/$APP_NAME"; do
                    if [ -f "$_candidate" ]; then
                        APP_BUNDLE="$_candidate"
                        break
                    fi
                done
                [ -n "$APP_BUNDLE" ] || ui_die "the build produced no desktop binary"
                ;;
            *) APP_BUNDLE="" ;;
        esac
        install_app_bundle "$APP_BUNDLE"
        remove_legacy_desktop_app
        APP_STATE="$(ui_tilde "$APP_PATH")"
        step_ok "$(ui_tilde "$APP_PATH")"
    fi
fi

# --- GNOME desktop entry (Linux only) ---------------------------------------------
GNOME_STATE=""
if [ "$WITH_UI" = 1 ] && [ "$OS" = Linux ]; then
    step_begin
    if [ -n "$APP_PATH" ]; then
        # Cross-run idempotency: an icon size that changed since the last run
        # would otherwise leave the old one behind alongside the new one.
        if [ "$BUILD_FROM_SOURCE" = 1 ]; then
            ICON_SRC="$APP_SRC_DIR/src-tauri/icons/icon.png"
        else
            ICON_SRC="$STAGE_DIR/icon.png"
        fi

        install_desktop_entry "$ICON_SRC"

        if [ -n "$OLD_DESKTOP_ICON" ] && [ "$OLD_DESKTOP_ICON" != "$ARIADNE_DESKTOP_ICON" ]; then
            rm -f "$OLD_DESKTOP_ICON"
        fi

        if [ -n "$ARIADNE_DESKTOP_ICON" ]; then
            GNOME_STATE="$(ui_tilde "$ARIADNE_DESKTOP_ENTRY")"
            step_ok "$GNOME_STATE"
        else
            GNOME_STATE="$(ui_tilde "$ARIADNE_DESKTOP_ENTRY") - no icon found"
            step_ok "no icon found"
        fi
    else
        GNOME_STATE="not registered - $APP_NAME was not installed"
        step_skip "$APP_NAME was not installed"
    fi
fi

# --- completions ------------------------------------------------------------------
COMPLETION_SHELLS=""
if [ "$WITH_COMPLETIONS" = 1 ]; then
    step_begin
    # Completions are dynamic: the shell sources a shim that calls back into
    # the ariadne binary on TAB, which queries the daemon for live candidates
    # (task/goal/session ids, profile names). Remove static files from older
    # installs so they cannot shadow the dynamic registration.
    rm -f "$ARIADNE_BASH_COMPLETION" "$ARIADNE_ZSH_COMPLETION"

    # The block itself is written by the binary being installed
    # (`ariadne completions install`), so the rc lines have one author and a
    # user can add or repair them the same way later. Only the shells that
    # already have a startup file here are registered, as before.
    if [ -f "$ARIADNE_BASHRC" ]; then
        run_logged "$PREFIX/ariadne" completions install --shell bash \
            && COMPLETION_SHELLS="bash"
    fi

    if [ -f "$ARIADNE_ZSHRC" ]; then
        run_logged "$PREFIX/ariadne" completions install --shell zsh \
            && COMPLETION_SHELLS="${COMPLETION_SHELLS:+$COMPLETION_SHELLS, }zsh"
    fi

    if [ -n "$COMPLETION_SHELLS" ]; then
        step_ok "$COMPLETION_SHELLS - new shells only"
    else
        step_skip "no ~/.bashrc or ~/.zshrc found"
    fi
fi

# --- daemon service -----------------------------------------------------------------
DAEMON_STATE="not started"
if [ "$WITH_SERVICE" = 1 ]; then
    step_begin
    mkdir -p "$ARIADNE_HOME"
    case "$OS" in
        Darwin)
            mkdir -p "$(dirname "$ARIADNE_PLIST")"
            cat > "$ARIADNE_PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key><string>$ARIADNE_PLIST_LABEL</string>
    <key>ProgramArguments</key>
    <array><string>$PREFIX/ariadned</string></array>
    <key>EnvironmentVariables</key>
    <dict>
        <!-- launchd services get a bare PATH; preserve access to git, agent
             CLIs and optional multiplexers through the installing user's PATH. -->
        <key>PATH</key><string>$PATH</string>
    </dict>
    <key>RunAtLoad</key><true/>
    <key>KeepAlive</key>
    <dict><key>SuccessfulExit</key><false/></dict>
    <key>SoftResourceLimits</key>
    <dict><key>NumberOfFiles</key><integer>4096</integer></dict>
    <key>ThrottleInterval</key><integer>10</integer>
    <!-- With no ProcessType, launchd throttles the job and everything it
         starts to the utility level, which keeps the agents' builds and
         tests on the efficiency cores. Interactive is what an app gets. -->
    <key>ProcessType</key><string>Interactive</string>
    <key>StandardOutPath</key><string>$ARIADNE_HOME/ariadned.log</string>
    <key>StandardErrorPath</key><string>$ARIADNE_HOME/ariadned.log</string>
</dict>
</plist>
EOF
            # A bootout just issued (above, or from a previous run already
            # idle) can still be unwinding the old job under the same label;
            # bootstrap then fails with "Bootstrap failed: 5: Input/output
            # error" even though ui_stop_daemon already waited for it. Retry
            # rather than fail the install on what is only ever a losing race.
            BOOTSTRAP_OK=0
            for _ in $(seq 1 5); do
                if run_logged launchctl bootstrap "gui/$(id -u)" "$ARIADNE_PLIST"; then
                    BOOTSTRAP_OK=1
                    break
                fi
                sleep 1
            done
            [ "$BOOTSTRAP_OK" = 1 ] || ui_die "launchctl bootstrap failed"
            ;;
        Linux)
            mkdir -p "$(dirname "$ARIADNE_UNIT")"
            cat > "$ARIADNE_UNIT" <<EOF
[Unit]
Description=Ariadne coding-agent orchestrator daemon

[Service]
ExecStart=$PREFIX/ariadned
# systemd user services also get a minimal PATH.
Environment="PATH=$PATH"
LimitNOFILE=4096
# Relays in tmux must survive a daemon stop or restart.
KillMode=process
Restart=on-failure
RestartSec=10

[Install]
WantedBy=default.target
EOF
            run_logged systemctl --user daemon-reload \
                || ui_die "systemctl --user daemon-reload failed"
            run_logged systemctl --user enable ariadned.service || true
            run_logged systemctl --user restart ariadned.service \
                || ui_die "systemctl --user restart ariadned.service failed"
            ;;
        *)
            ui_die "unsupported OS for service setup: $OS (use --no-service and run ariadned yourself)"
            ;;
    esac
    step_ok

    step_begin
    for _ in $(seq 1 30); do
        if run_logged "$PREFIX/ariadne" daemon status; then
            DAEMON_STATE="running"
            break
        fi
        sleep 1
    done
    if [ "$DAEMON_STATE" = "running" ]; then
        step_ok
    else
        ui_die "no answer after 30s - see $(ui_tilde "$ARIADNE_HOME/ariadned.log")"
    fi
fi

# Keep validated GUI ownership records when this session cannot install a GUI.
if [ "$SESSION_SKIP" = 1 ]; then
    APP_PATH="$OLD_APP"
    ARIADNE_DESKTOP_ICON="$OLD_DESKTOP_ICON"
    if [ -n "$MANIFEST_DESKTOP_ENTRY" ] \
        && ui_manifest_path_is_expected ARIADNE_DESKTOP_ENTRY "$MANIFEST_DESKTOP_ENTRY" "$PREFIX"; then
        ARIADNE_DESKTOP_ENTRY="$MANIFEST_DESKTOP_ENTRY"
        GNOME_STATE="preserved - $APP_SKIP_REASON"
    fi
fi

# --- manifest (read by uninstall.sh) ---------------------------------------------------
step_begin
mkdir -p "$ARIADNE_HOME"
ui_validate_install_manifest_value ARIADNE_PREFIX "$PREFIX"
ui_validate_install_manifest_value ARIADNE_RELEASE_REPOSITORY "$RELEASE_REPO"
ui_validate_install_manifest_value ARIADNE_BASH_COMPLETION "$ARIADNE_BASH_COMPLETION"
ui_validate_install_manifest_value ARIADNE_ZSH_COMPLETION "$ARIADNE_ZSH_COMPLETION"
ui_validate_install_manifest_value ARIADNE_PLIST "$ARIADNE_PLIST"
ui_validate_install_manifest_value ARIADNE_UNIT "$ARIADNE_UNIT"
[ -z "$APP_PATH" ] || ui_validate_install_manifest_value ARIADNE_APP "$APP_PATH"
if [ -n "$GNOME_STATE" ] && [ -n "$APP_PATH" ] && [ "$OS" = Linux ]; then
    ui_validate_install_manifest_value ARIADNE_DESKTOP_ENTRY "$ARIADNE_DESKTOP_ENTRY"
    [ -z "$ARIADNE_DESKTOP_ICON" ] \
        || ui_validate_install_manifest_value ARIADNE_DESKTOP_ICON "$ARIADNE_DESKTOP_ICON"
fi
printf '%s\n' '# Written by scripts/install.sh — read by scripts/uninstall.sh as data.' > "$ARIADNE_MANIFEST"
ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_PREFIX "$PREFIX"
[ -z "$RELEASE_REPO" ] || ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_RELEASE_REPOSITORY "$RELEASE_REPO"
ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_BASH_COMPLETION "$ARIADNE_BASH_COMPLETION"
ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_ZSH_COMPLETION "$ARIADNE_ZSH_COMPLETION"
ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_PLIST "$ARIADNE_PLIST"
ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_UNIT "$ARIADNE_UNIT"
# Absent when the app was skipped; uninstall.sh then has nothing to remove.
[ -n "$APP_PATH" ] \
    && ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_APP "$APP_PATH"
# Absent unless this run registered the GNOME entry; the icon line is only
# added once one was actually found and installed.
if [ -n "$GNOME_STATE" ] && [ -n "$APP_PATH" ] && [ "$OS" = Linux ]; then
    ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_DESKTOP_ENTRY "$ARIADNE_DESKTOP_ENTRY"
    [ -n "$ARIADNE_DESKTOP_ICON" ] \
        && ui_write_install_manifest_value "$ARIADNE_MANIFEST" ARIADNE_DESKTOP_ICON "$ARIADNE_DESKTOP_ICON"
fi
step_ok

# --- checkup ----------------------------------------------------------------------------
# Everything is installed and the daemon has answered, so the install itself
# has succeeded; this is the report on what the finished machine looks like.
# doctor exits 1 when it finds something broken — a missing agent CLI, an
# unwritable directory — and none of that unmakes the install, so its verdict
# is shown and never allowed to fail the script. The binary is the one just
# installed, not whatever an older PATH entry answers to.
DOCTOR_STATE="ok"
step_begin
if [ "$UI_QUIET" = 1 ]; then
    # --quiet is errors and the summary only: the report goes to the log.
    run_logged "$PREFIX/ariadne" doctor || DOCTOR_STATE="reported problems"
else
    run_interactive "$PREFIX/ariadne" doctor || DOCTOR_STATE="reported problems"
fi
if [ "$DOCTOR_STATE" = "ok" ]; then
    step_ok
else
    step_ok "$DOCTOR_STATE - see the report above"
fi

# --- summary ----------------------------------------------------------------------------
printf '\n%sAriadne installed.%s\n\n' "$UI_B$UI_GREEN" "$UI_R"
if [ "$BUILD_FROM_SOURCE" = 1 ]; then
    ui_field "source" "built from $(ui_tilde "$REPO_DIR")"
else
    ui_field "source" "release $RESOLVED_TAG ($TARGET), attestation verified"
fi
ui_field "binaries" "$(ui_tilde "$PREFIX")/{ariadne,ariadned}"
if [ "$WITH_SERVICE" = 1 ]; then
    ui_field "service" "$SERVICE_DESC - daemon $DAEMON_STATE"
else
    ui_field "service" "not registered (--no-service) - run ariadned yourself"
fi
if [ "$WITH_COMPLETIONS" = 1 ]; then
    ui_field "completions" "${COMPLETION_SHELLS:-none - no ~/.bashrc or ~/.zshrc}"
else
    ui_field "completions" "not installed (--no-completions)"
fi
ui_field "desktop app" "$APP_STATE"
[ -n "$GNOME_STATE" ] && ui_field "gnome entry" "$GNOME_STATE"
ui_field "checkup" "ariadne doctor - $DOCTOR_STATE"
ui_field "manifest" "$(ui_tilde "$ARIADNE_MANIFEST")"
ui_field "log" "$(ui_tilde "$LOG_FILE")"
printf '\n'

case ":$PATH:" in
    *":$PREFIX:"*) ;;
    *) ui_warn "$PREFIX is not on your PATH - add: export PATH=\"$PREFIX:\$PATH\"" ;;
esac

if [ "$WITH_SERVICE" = 1 ]; then
    case "$OS" in
        Darwin) STOP_HINT="launchctl bootout gui/\$(id -u)/$ARIADNE_PLIST_LABEL" ;;
        Linux) STOP_HINT="systemctl --user stop ariadned" ;;
    esac
    printf '  %sthe daemon restarts on failure; stop it with: %s%s\n' \
        "$UI_D" "$STOP_HINT" "$UI_R"
fi
printf "  %sTry:%s %sariadne task create -d '...' --repo /path/to/repo --model AGENT:MODEL%s\n\n" \
    "$UI_D" "$UI_R" "$UI_CYAN" "$UI_R"
