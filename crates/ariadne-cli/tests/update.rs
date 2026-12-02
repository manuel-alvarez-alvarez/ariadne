use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use axum::{Json, Router, routing::get};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::UnixListener;

const TARGET: &str = if cfg!(target_os = "macos") {
    if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    }
} else if cfg!(target_arch = "aarch64") {
    "aarch64-unknown-linux-gnu"
} else {
    "x86_64-unknown-linux-gnu"
};
const REPOSITORY: &str = "test-owner/fork";

#[test]
fn check_identifies_the_local_installation_without_a_daemon() {
    let home = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ariadne"))
        .args(["--format", "json", "update", "check"])
        .env("ARIADNE_HOME", home.path())
        .env("ARIADNE_ENDPOINT", "/missing-ariadne-test.sock")
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["target"], "local");
    assert_eq!(result["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(result["can_install"], false);
}

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct Installation {
    home: TempDir,
    prefix: PathBuf,
    socket: PathBuf,
}

impl Installation {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let prefix = home.path().join("custom prefix");
        let socket = home.path().join("ariadne.sock");
        fs::create_dir(&prefix).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_ariadne"), prefix.join("ariadne")).unwrap();
        fs::write(prefix.join("ariadned"), "old daemon").unwrap();
        fs::set_permissions(prefix.join("ariadned"), fs::Permissions::from_mode(0o755)).unwrap();
        let repository = option_env!("ARIADNE_RELEASE_REPOSITORY").unwrap_or(REPOSITORY);
        fs::write(
            home.path().join("install.env"),
            format!(
                "ARIADNE_PREFIX={}\nARIADNE_RELEASE_REPOSITORY={repository}\n",
                prefix.display()
            ),
        )
        .unwrap();
        script(
            &prefix.join("gh"),
            r#"if [ "$1" = api ]; then
    case "$*" in *releases/latest) ;;
    *) exit 0 ;;
    esac
    case "$RELEASE" in
      unavailable) printf 'gh: Not Found (HTTP 404)\n' >&2; exit 1 ;;
      failed) printf 'gh: network failure\n' >&2; exit 1 ;;
      *) cat "$ARIADNE_HOME/release.json" ;;
    esac
elif [ "$1" = --version ]; then
    echo 'gh version 2.102.0'
elif [ "$1 $2" = 'release download' ]; then
    [ "$3" = v99.0.0 ]
    cp "$ARIADNE_HOME/$7" "$9/$7"
elif [ "$1 $2" = 'attestation verify' ]; then
    repo=$(sed -n 's/^ARIADNE_RELEASE_REPOSITORY=//p' "$ARIADNE_HOME/install.env")
    [ "$4 $5 $6 $7 $8 $9" = "--repo $repo --signer-workflow $repo/.github/workflows/release.yml --source-ref refs/tags/v99.0.0" ]
    printf '%s\n' "${3##*/}" >> "$ARIADNE_HOME/verified"
    if [ "$RELEASE" = reject ]; then
        case "$3" in *ariadne-desktop-*) exit 1 ;; esac
        [ "$(uname -s)" = Linux ]
    fi
else
    exit 1
fi"#,
        );
        Self {
            home,
            prefix,
            socket,
        }
    }

    fn release(&self, version: &str, assets: &[&str]) {
        let assets: Vec<_> = assets
            .iter()
            .map(|name| json!({"name": name, "state": "uploaded"}))
            .collect();
        fs::write(
            self.home.path().join("release.json"),
            json!({
                "tag_name": version, "prerelease": false, "draft": false, "assets": assets,
            })
            .to_string(),
        )
        .unwrap();
    }

    fn command(&self, release: &str) -> tokio::process::Command {
        let path = std::env::join_paths(
            std::iter::once(self.prefix.clone())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        let mut command = tokio::process::Command::new(self.prefix.join("ariadne"));
        command
            .args(["--format", "json", "update"])
            .env("PATH", path)
            .env("ARIADNE_HOME", self.home.path())
            .env("RELEASE", release)
            .kill_on_drop(true);
        command
    }

    fn archive(&self, asset: &str, sources: &[&str]) {
        let output = Command::new("tar")
            .arg("-czf")
            .arg(self.home.path().join(asset))
            .arg("-C")
            .arg(self.home.path().join("payload"))
            .args(sources)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    fn stage_payload(&self) -> String {
        let asset = format!("ariadne-{TARGET}.tar.gz");
        let payload = self.home.path().join("payload");
        fs::create_dir(&payload).unwrap();
        script(
            &payload.join("ariadne"),
            r#"if [ "$*" = "daemon maintenance --help" ]; then
    exit 0
fi
[ "$1" = daemon ]
[ "$4" = restart ]
[ "$(cat "$ARIADNE_HOME/maintenance")" = ready ]
touch "$ARIADNE_HOME/restarted""#,
        );
        script(
            &payload.join("ariadned"),
            "test \"$1\" = --maintenance-protocol\necho 1",
        );
        self.archive(&asset, &["ariadne", "ariadned"]);
        if cfg!(target_os = "linux") {
            script(&self.prefix.join("ariadne-desktop"), "echo old Desktop");
            script(&payload.join("ariadne-desktop"), "echo new Desktop");
            let desktop = format!("ariadne-desktop-{TARGET}.tar.gz");
            self.archive(&desktop, &["ariadne-desktop"]);
            self.release("v99.0.0", &[&asset, &desktop]);
            use std::io::Write;
            let file = self.home.path().join("install.env");
            let mut record = fs::OpenOptions::new().append(true).open(file).unwrap();
            writeln!(
                record,
                "ARIADNE_APP={}",
                self.prefix.join("ariadne-desktop").display()
            )
            .unwrap();
        } else {
            self.release("v99.0.0", &[&asset]);
        }
        asset
    }

    async fn daemon(&self) -> tokio::task::JoinHandle<()> {
        let root = self.home.path().to_path_buf();
        let version_root = root.clone();
        let health_root = root.clone();
        let prefix = self.prefix.clone();
        let app = Router::new()
            .route("/v1/version", get(move || {
                let prefix = prefix.clone();
                let root = version_root.clone();
                async move {
                    let version = if root.join("restarted").exists() { "99.0.0" } else { env!("CARGO_PKG_VERSION") };
                    Json(json!({"name":"ariadned", "version": version,
                        "release_repository": option_env!("ARIADNE_RELEASE_REPOSITORY").unwrap_or(REPOSITORY),
                        "release_target": TARGET, "release_prefix": prefix}))
                }
            }))
            .route("/v1/health", get(move || {
                let root = health_root.clone();
                async move {
                    let pid = if root.join("restarted").exists() { 222 } else { 111 };
                    Json(json!({"status":"ok", "uptime_secs":0, "pid":pid}))
                }
            }))
            .route("/v1/maintenance", get(|| async { Json(json!({"active":false,"ready":false})) })
                .post(move |Json(body): Json<Value>| {
                    let root = root.clone();
                    async move {
                        let file = root.join("maintenance");
                        let active = body["active"].as_bool().unwrap();
                        let ready = active && file.exists();
                        fs::write(file, if !active { "released" } else if ready { "ready" } else { "draining" }).unwrap();
                        Json(json!({"active":active, "ready":ready}))
                    }
                }));
        let listener = UnixListener::bind(&self.socket).unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() })
    }
}

#[tokio::test]
async fn check_distinguishes_release_results() {
    let machine = Installation::new();
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    machine.release(&current, &[]);
    let output = machine
        .command("normal")
        .arg("check")
        .output()
        .await
        .unwrap();
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["status"], "up_to_date");
    machine.release("v99.0.0", &[]);
    let output = machine
        .command("normal")
        .arg("check")
        .output()
        .await
        .unwrap();
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["status"], "missing_assets");
    assert_eq!(answer["available"], "v99.0.0");
    assert_eq!(answer["platform"], TARGET);
    let output = machine
        .command("unavailable")
        .arg("check")
        .output()
        .await
        .unwrap();
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["status"], "unavailable");
    assert!(answer["available"].is_null());
    let output = machine
        .command("failed")
        .arg("check")
        .output()
        .await
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Check failed for local"));
}

#[tokio::test]
async fn verification_failure_preserves_the_install_and_admission() {
    let machine = Installation::new();
    let asset = machine.stage_payload();
    let daemon = machine.daemon().await;
    let original_cli = fs::read(machine.prefix.join("ariadne")).unwrap();
    let output = machine
        .command("reject")
        .arg("install")
        .output()
        .await
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("Verification failed"));
    assert_eq!(
        fs::read(machine.prefix.join("ariadne")).unwrap(),
        original_cli
    );
    assert_eq!(
        fs::read_to_string(machine.prefix.join("ariadned")).unwrap(),
        "old daemon"
    );
    let verified = fs::read_to_string(machine.home.path().join("verified")).unwrap();
    let mut assets = vec![asset];
    if cfg!(target_os = "linux") {
        assets.push(format!("ariadne-desktop-{TARGET}.tar.gz"));
    }
    assert_eq!(verified.lines().collect::<Vec<_>>(), assets);
    assert!(!machine.home.path().join("maintenance").exists());
    daemon.abort();
}

#[tokio::test]
async fn install_waits_for_drain_and_checks_the_restarted_release() {
    let machine = Installation::new();
    let asset = machine.stage_payload();
    let daemon = machine.daemon().await;
    let output = machine
        .command("normal")
        .args(["install", "--tag", "v99.0.0"])
        .output()
        .await
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["status"], "installed");
    assert_eq!(answer["available"], "v99.0.0");
    assert_eq!(answer["relaunch_desktop"], cfg!(target_os = "linux"));
    if cfg!(target_os = "linux") {
        assert!(
            fs::read_to_string(machine.prefix.join("ariadne-desktop"))
                .unwrap()
                .contains("new Desktop")
        );
    }
    let verified = fs::read_to_string(machine.home.path().join("verified")).unwrap();
    let mut assets = vec![asset];
    if cfg!(target_os = "linux") {
        assets.push(format!("ariadne-desktop-{TARGET}.tar.gz"));
    }
    assert_eq!(verified.lines().collect::<Vec<_>>(), assets);
    assert_eq!(
        fs::read_to_string(machine.home.path().join("maintenance")).unwrap(),
        "released"
    );
    assert_eq!(
        fs::read(machine.prefix.join("ariadned")).unwrap(),
        fs::read(machine.home.path().join("payload/ariadned")).unwrap()
    );
    assert!(machine.home.path().join("restarted").exists());
    daemon.abort();
}

#[tokio::test]
async fn named_install_requests_only_the_selected_ssh_hosts_release_binaries() {
    let machine = Installation::new();
    let asset = format!("ariadne-{TARGET}.tar.gz");
    machine.release("v99.0.0", &[&asset]);
    let app = Router::new()
        .route(
            "/v1/hosts",
            get(|| async {
                Json(json!([{
                    "name":"work", "kind":"ssh", "status":"ready",
                    "sync":{"state":"in_sync", "missing_repositories":[], "skipped_permissions":0}
                }]))
            }),
        )
        .route(
            "/v1/hosts/work/version",
            get(|| async {
                Json(json!({
                    "name":"ariadned", "version":"1.0.0", "release_repository":REPOSITORY,
                    "release_target":TARGET, "release_prefix":"/opt/custom bin"
                }))
            }),
        )
        .route(
            "/v1/hosts/work/update",
            axum::routing::post(|Json(body): Json<Value>| async move {
                assert_eq!(
                    body,
                    json!({ "source": {
                        "kind":"installed_release", "repository":REPOSITORY, "tag":"v99.0.0",
                        "current":"1.0.0", "prefix":"/opt/custom bin"
                    }})
                );
                Json(json!({"name":"work", "state":"complete", "steps":[]}))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let daemon = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let output = machine
        .command("normal")
        .args(["install", "--endpoint", &endpoint, "--host", "work"])
        .output()
        .await
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["target"], "work");
    assert_eq!(answer["status"], "installed");
    daemon.abort();
}

#[tokio::test]
async fn direct_endpoint_has_release_information_and_manual_upgrade_guidance() {
    let machine = Installation::new();
    let asset = format!("ariadne-{TARGET}.tar.gz");
    machine.release("v99.0.0", &[&asset]);
    let daemon = machine.daemon().await;
    let endpoint = machine.socket.to_str().unwrap();
    let output = machine
        .command("normal")
        .args(["check", "--endpoint", endpoint])
        .output()
        .await
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["target"], endpoint);
    assert_eq!(answer["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(answer["available"], "v99.0.0");
    assert_eq!(answer["can_install"], false);
    assert!(
        answer["message"]
            .as_str()
            .unwrap()
            .contains("original installation method")
    );
    daemon.abort();
}
