//! `admin bridge enable-harness` and `disable-harness`: the command writes
//! the user's own `bridge_user_host_prefs` row for the harness, bound to the
//! resolved user, and refuses a reference that names nobody. `--host` names
//! the host and is required.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use clap::Parser;
use clap::error::ErrorKind;
use systemprompt_cli::{CommandContext, EnvOverrides};
use systemprompt_database::DbPool;
use systemprompt_extension::cli::{CliConfig, OutputFormat};
use systemprompt_identifiers::UserId;
use systemprompt_identity_entry::cli::bridge::{self, BridgeCommands};
use systemprompt_test_fixtures::{
    seed_user_row, test_app_context, test_database_url, test_db_pool,
};
use uuid::Uuid;

#[derive(Debug, Parser)]
struct Harness {
    #[command(subcommand)]
    cmd: BridgeCommands,
}

fn parse(args: &[&str]) -> BridgeCommands {
    Harness::try_parse_from(std::iter::once("bridge").chain(args.iter().copied()))
        .unwrap_or_else(|e| panic!("parse {args:?}: {e}"))
        .cmd
}

async fn ctx() -> CommandContext {
    let url = test_database_url();
    crate::boot_ctx::with_app_boot(
        CliConfig::new()
            .with_interactive(false)
            .with_output_format(OutputFormat::Json),
        EnvOverrides::default(),
        test_app_context(&url).await,
    )
}

async fn seeded_user(pool: &DbPool) -> (String, String) {
    let id = format!("harnessuser-{}", Uuid::new_v4().simple());
    let email = format!("{id}@harness.invalid");
    seed_user_row(pool, &UserId::new(&id), &email)
        .await
        .expect("seed user");
    (id, email)
}

async fn harness_row(pool: &DbPool, user: &str) -> Option<bool> {
    let p = pool.pool();
    sqlx::query_scalar::<_, bool>(
        "SELECT enabled FROM bridge_user_host_prefs WHERE user_id = $1 AND host_id = 'harness'",
    )
    .bind(user)
    .fetch_optional(&*p)
    .await
    .expect("read host prefs")
}

async fn run(command: &str, reference: &str) -> anyhow::Result<()> {
    bridge::execute(
        parse(&[command, "--user-id", reference, "--host", "harness"]),
        &crate::boot_ctx::identity(&ctx().await),
    )
    .await
    .map(drop)
}

#[test]
fn both_commands_parse_with_a_user_reference() {
    assert!(matches!(
        parse(&["enable-harness", "--user-id", "u1", "--host", "harness"]),
        BridgeCommands::EnableHarness(_)
    ));
    assert!(matches!(
        parse(&["disable-harness", "--user-id", "u1", "--host", "harness"]),
        BridgeCommands::DisableHarness(_)
    ));
    assert!(
        Harness::try_parse_from(["bridge", "enable-harness", "--host", "harness"]).is_err(),
        "the user is required"
    );
}

#[test]
fn omitting_the_host_is_refused_as_a_usage_error() {
    for command in ["enable-harness", "disable-harness"] {
        let err = Harness::try_parse_from(["bridge", command, "--user-id", "u1"])
            .expect_err("the host is required");
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument, "{err}");
        assert!(err.to_string().contains("--host"), "{err}");
    }
}

#[tokio::test]
async fn enabling_then_disabling_writes_the_users_own_row() {
    let pool = test_db_pool().await;
    let (user, email) = seeded_user(&pool).await;
    assert_eq!(harness_row(&pool, &user).await, None);

    run("enable-harness", &email).await.expect("enable");
    assert_eq!(
        harness_row(&pool, &user).await,
        Some(true),
        "the row is bound to the resolved user, not the email"
    );

    run("disable-harness", &user).await.expect("disable");
    assert_eq!(
        harness_row(&pool, &user).await,
        Some(false),
        "disabling the harness is never refused as the last host"
    );
}

#[tokio::test]
async fn an_unknown_reference_is_refused_and_writes_nothing() {
    let pool = test_db_pool().await;
    let absent = format!("nobody-{}", Uuid::new_v4().simple());

    let err = run("enable-harness", &absent)
        .await
        .expect_err("an unknown user must not be enabled");

    assert!(format!("{err:#}").contains(&absent), "{err:#}");
    assert_eq!(harness_row(&pool, &absent).await, None);
}
