//! Public service cleanup previews and confirms termination of only an owned
//! marked child.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command};
use systemprompt_test_fixtures::AppContextSeeds as _;

use clap::Parser;
use systemprompt_cli::infrastructure::services::{self, ServicesCommands};
use systemprompt_cli::{EnvOverrides, ScriptedPrompter};
use systemprompt_database::{CreateServiceInput, ServiceModule, ServiceStatus};
use systemprompt_extension::cli::{CliConfig, OutputFormat};
use systemprompt_identifiers::{ServiceName, SpawnNonce};
use systemprompt_models::subprocess::{AGENT_NAME_ENV, SPAWN_NONCE_ENV, SUBPROCESS_MARKER_ENV};
use systemprompt_test_fixtures::{
    DisposableDb, bounded_output, ensure_test_bootstrap, test_app_context,
};

const HELPER: &str =
    "commands::infrastructure::services_cleanup_owned_lifecycle::cleanup_owned_helper";
const SERVICE: &str = "owned_cleanup_agent";
#[derive(Debug, Parser)]
struct Harness {
    #[command(subcommand)]
    command: ServicesCommands,
}
fn parse(args: &[&str]) -> ServicesCommands {
    Harness::try_parse_from(std::iter::once("services").chain(args.iter().copied()))
        .expect("parse services")
        .command
}

struct OwnedChild(Option<Child>);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

#[tokio::test]
#[ignore = "re-executed by dry_run_and_cancellation_preserve_owned_service_before_confirmed_cleanup"]
async fn cleanup_owned_helper() {
    let database = DisposableDb::with_schema("cli_services_cleanup_owned").await;
    // SAFETY: the ignored helper is process-isolated and configuration is not
    // initialized.
    unsafe {
        std::env::set_var("DATABASE_URL", database.url());
        std::env::set_var("TEST_DATABASE_URL", database.url());
    }
    ensure_test_bootstrap();
    let shim = tempfile::tempdir().expect("command shim");
    let lsof = shim.path().join("lsof");
    let pkill = shim.path().join("pkill");
    let pkill_log = shim.path().join("pkill.log");
    std::fs::write(&lsof, "#!/bin/sh\nexit 1\n").expect("lsof shim");
    std::fs::write(
        &pkill,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 1\n",
            pkill_log.display()
        ),
    )
    .expect("pkill shim");
    std::fs::set_permissions(&lsof, std::fs::Permissions::from_mode(0o700))
        .expect("lsof executable");
    std::fs::set_permissions(&pkill, std::fs::Permissions::from_mode(0o700))
        .expect("pkill executable");
    let mut paths = vec![shim.path().to_path_buf()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").expect("PATH"),
    ));
    // SAFETY: this ignored helper owns its process environment.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(paths).expect("shim PATH"));
    }
    // Why: macOS withholds the environment of hardened system binaries such as
    // `/bin/sleep`, so the marked child is an ordinary interpreter, used only
    // once it reports that it is the live image.
    let nonce = SpawnNonce::generate();
    let mut child = Command::new("python3")
        .args([
            "-c",
            "import time\nprint('ready', flush=True)\ntime.sleep(60)",
        ])
        .env(SUBPROCESS_MARKER_ENV, "1")
        .env(AGENT_NAME_ENV, SERVICE)
        .env(SPAWN_NONCE_ENV, nonce.as_str())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("owned marked child");
    {
        use std::io::BufRead;
        let mut ready = String::new();
        std::io::BufReader::new(child.stdout.take().expect("child stdout"))
            .read_line(&mut ready)
            .expect("owned child reports ready");
    }
    let pid = child.id();
    let mut child = OwnedChild(Some(child));
    let pool = database.test_pool().await;
    let app = test_app_context(database.url()).await;
    let repo = app.service_repository().clone();
    let service = ServiceName::new(SERVICE);
    repo.create_service(CreateServiceInput {
        name: &service,
        module_name: ServiceModule::Agent,
        status: ServiceStatus::Running,
        port: 0,
        binary_mtime: None,
    })
    .await
    .expect("service row");
    repo.update_service_pid(
        ServiceModule::Agent,
        &service,
        i32::try_from(pid).expect("PID range"),
        &nonce,
    )
    .await
    .expect("service PID");
    let base = CliConfig::new().with_output_format(OutputFormat::Json);
    let dry = crate::boot_ctx::with_app_boot(
        base.clone().with_interactive(false),
        EnvOverrides::default(),
        app.clone(),
    );
    println!("BEGIN_DRY");
    crate::boot_ctx::rendered(
        &dry,
        services::execute(parse(&["cleanup", "--dry-run"]), &dry).await,
    )
    .expect("dry run");
    println!("END_DRY");
    assert!(
        child
            .0
            .as_mut()
            .expect("child")
            .try_wait()
            .expect("poll after dry run")
            .is_none()
    );
    assert_eq!(
        repo.find_service_by_name(ServiceModule::Agent, &service)
            .await
            .expect("row after dry run")
            .expect("row")
            .status,
        ServiceStatus::Running
    );
    let cancel = crate::boot_ctx::with_app_boot(
        base.with_interactive(true).with_assume_terminal(true),
        EnvOverrides::default(),
        app,
    )
    .with_prompter(Box::new(ScriptedPrompter::new(["no"])));
    let cancelled = services::execute(parse(&["cleanup"]), &cancel)
        .await
        .expect_err("cancel cleanup");
    println!("CANCELLED={}", serde_json::json!(format!("{cancelled:#}")));
    assert!(
        child
            .0
            .as_mut()
            .expect("child")
            .try_wait()
            .expect("poll after cancel")
            .is_none()
    );
    assert_eq!(
        repo.find_service_by_name(ServiceModule::Agent, &service)
            .await
            .expect("row after cancel")
            .expect("row")
            .status,
        ServiceStatus::Running
    );
    println!("BEGIN_CONFIRMED");
    crate::boot_ctx::rendered(
        &dry,
        services::execute(parse(&["cleanup", "--yes"]), &dry).await,
    )
    .expect("confirmed cleanup");
    println!("END_CONFIRMED");
    assert!(
        !systemprompt_loader::subprocess::is_running(pid).await,
        "owned child not terminated"
    );
    child.0.take();
    assert_eq!(
        repo.find_service_by_name(ServiceModule::Agent, &service)
            .await
            .expect("row after cleanup")
            .expect("row")
            .status,
        ServiceStatus::Stopped
    );
    assert!(
        !pkill_log.exists(),
        "unsafe API pattern must be rejected before pkill"
    );
    drop(cancel);
    drop(dry);
    drop(repo);
    pool.write_pool().close().await;
    drop(pool);
    database.drop_now().await;
}

fn marked<'a>(s: &'a str, b: &str, e: &str) -> serde_json::Value {
    serde_json::from_str(
        s.split_once(b)
            .and_then(|(_, t)| t.split_once(e))
            .map(|(v, _)| v.trim())
            .expect("markers"),
    )
    .expect("artifact")
}
fn field<'a>(v: &'a serde_json::Value, h: &str) -> &'a serde_json::Value {
    &v["sections"]
        .as_array()
        .expect("sections")
        .iter()
        .find(|s| s["heading"] == h)
        .unwrap_or_else(|| panic!("missing {h}: {v}"))["content"]
}
#[test]
fn dry_run_and_cancellation_preserve_owned_service_before_confirmed_cleanup() {
    let mut cmd = Command::new(std::env::current_exe().expect("unit binary"));
    cmd.args(["--exact", HELPER, "--ignored", "--nocapture"]);
    let output = bounded_output(cmd, "services cleanup owned lifecycle");
    let sanitize = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .split_whitespace()
            .map(|word| {
                if word.contains("postgres://") || word.contains("postgresql://") {
                    "<redacted-database-url>"
                } else {
                    word
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert!(
        output.status.success(),
        "cleanup helper failed\nstdout: {}\nstderr: {}",
        sanitize(&output.stdout),
        sanitize(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("UTF-8");
    let dry = marked(&stdout, "BEGIN_DRY", "END_DRY");
    assert_eq!(field(&dry, "services_cleaned"), 1);
    assert_eq!(field(&dry, "dry_run"), true);
    assert!(
        stdout.contains("CANCELLED=\"Operation cancelled"),
        "{stdout}"
    );
    let done = marked(&stdout, "BEGIN_CONFIRMED", "END_CONFIRMED");
    assert_eq!(field(&done, "services_cleaned"), 1);
    assert_eq!(field(&done, "dry_run"), false);
}
