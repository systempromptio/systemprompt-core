//! `admin documents grant` against a migrated database: a single grant, a
//! grant already held, the grantee rules (unknown id, unverified or inactive
//! address), the closed level set, a batch with one failing line and a
//! trashed target.

use std::io::Write as _;
use std::sync::Arc;

use clap::Parser;
use systemprompt_database::DbPool;
use systemprompt_files::documents::DocumentsHandles;
use systemprompt_files::documents::models::DocumentFolder;
use systemprompt_files::documents::service::NewFolderRequest;
use systemprompt_files_entry::cli::documents::{GrantArgs, GrantLevel, Grantee, grant};
use systemprompt_identifiers::{DocumentFolderId, TraceId, UserId};
use systemprompt_models::auth::{AuthenticatedUser, Permission};
use systemprompt_models::documents::AccessLevel;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_test_bootstrap, test_app_context, test_database_url,
};
use systemprompt_users::UserRepository;
use uuid::Uuid;

#[derive(Debug, Parser)]
struct Harness {
    #[command(flatten)]
    args: GrantArgs,
}

struct Setup {
    app: Arc<AppContext>,
    handles: Arc<DocumentsHandles>,
    users: UserRepository,
    operator: UserId,
}

async fn setup() -> Setup {
    ensure_test_bootstrap();
    let app = test_app_context(&test_database_url()).await;
    let handles = systemprompt_test_fixtures::documents_handles(&app);
    let users = UserRepository::new(app.db_pool());
    let operator = UserId::new(format!("grant-operator-{}", Uuid::new_v4().simple()));
    Setup {
        app,
        handles,
        users,
        operator,
    }
}

fn person(prefix: &str) -> AuthenticatedUser {
    let id = format!("{prefix}-{}", Uuid::new_v4().simple());
    AuthenticatedUser::new(
        UserId::new(id.clone()),
        id.clone(),
        format!("{id}@example.test"),
        vec![Permission::User],
    )
}

async fn registered(pool: &DbPool, prefix: &str, verified: bool) -> AuthenticatedUser {
    let user = person(prefix);
    sqlx::query(
        "INSERT INTO users (id, name, email, email_verified) VALUES ($1, $1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(user.id.as_str())
    .bind(&user.email)
    .bind(verified)
    .execute(&*pool.write_pool())
    .await
    .expect("user row");
    user
}

async fn deactivate(pool: &DbPool, user: &AuthenticatedUser) {
    sqlx::query("UPDATE users SET status = 'inactive' WHERE id = $1")
        .bind(user.id.as_str())
        .execute(&*pool.write_pool())
        .await
        .expect("deactivate");
}

async fn folder(setup: &Setup, owner: &AuthenticatedUser) -> DocumentFolder {
    setup
        .handles
        .service
        .clone()
        .expect("the document store is enabled")
        .create_folder(
            owner,
            NewFolderRequest {
                parent: None,
                name: format!("grant-{}", Uuid::new_v4().simple()),
            },
            &TraceId::generate(),
        )
        .await
        .expect("folder")
}

fn single(folder: &DocumentFolderId, to: &str, level: GrantLevel) -> GrantArgs {
    GrantArgs {
        document: None,
        folder: Some(folder.clone()),
        to: Some(to.parse::<Grantee>().expect("grantee")),
        level: Some(level),
        from_file: None,
    }
}

async fn held(setup: &Setup, folder: &DocumentFolderId, user: &UserId) -> Vec<AccessLevel> {
    setup
        .handles
        .repositories
        .grants
        .list_for_folder(folder)
        .await
        .expect("grants")
        .into_iter()
        .filter(|row| row.subject_kind == "user" && row.subject_value == user.as_str())
        .map(|row| row.access_level)
        .collect()
}

async fn run(setup: &Setup, args: &GrantArgs) -> anyhow::Result<()> {
    grant(args, &setup.operator, &setup.handles, &setup.users)
        .await
        .map(|_| ())
}

#[tokio::test]
async fn a_single_grant_applies_and_the_audit_names_the_operator_command() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let reader = registered(pool, "grant-reader", true).await;
    let target = folder(&setup, &owner).await;

    run(
        &setup,
        &single(&target.id, reader.id.as_str(), GrantLevel::Edit),
    )
    .await
    .expect("the grant applies");
    assert_eq!(
        held(&setup, &target.id, &reader.id).await,
        [AccessLevel::Edit]
    );

    let reason: Option<String> = sqlx::query_scalar(
        "SELECT reason FROM document_grant_events WHERE target_id::text = $1 AND subject_value = $2",
    )
    .bind(target.id.as_str())
    .bind(reader.id.as_str())
    .fetch_one(&*pool.write_pool())
    .await
    .expect("the grant audit row");
    let reason = reason.expect("the audit row carries a reason");
    assert!(reason.contains("admin documents grant"), "{reason}");
    assert!(reason.contains(setup.operator.as_str()), "{reason}");
}

#[tokio::test]
async fn a_grant_already_held_is_left_unchanged() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let reader = registered(pool, "grant-reader", true).await;
    let target = folder(&setup, &owner).await;
    let args = single(&target.id, reader.id.as_str(), GrantLevel::View);

    run(&setup, &args).await.expect("the first grant applies");
    run(&setup, &args).await.expect("the repeat is unchanged");
    assert_eq!(
        held(&setup, &target.id, &reader.id).await,
        [AccessLevel::View]
    );
}

#[tokio::test]
async fn an_unknown_user_is_refused() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let target = folder(&setup, &owner).await;
    let ghost = format!("grant-ghost-{}", Uuid::new_v4().simple());

    run(&setup, &single(&target.id, &ghost, GrantLevel::View))
        .await
        .expect_err("no such user");
    assert!(
        held(&setup, &target.id, &UserId::new(ghost))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn an_unverified_or_inactive_address_resolves_nobody() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let unverified = registered(pool, "grant-unverified", false).await;
    let inactive = registered(pool, "grant-inactive", true).await;
    deactivate(pool, &inactive).await;
    let target = folder(&setup, &owner).await;

    for user in [&unverified, &inactive] {
        run(&setup, &single(&target.id, &user.email, GrantLevel::View))
            .await
            .expect_err("the address does not resolve");
        assert!(held(&setup, &target.id, &user.id).await.is_empty());
    }
    run(
        &setup,
        &single(&target.id, inactive.id.as_str(), GrantLevel::View),
    )
    .await
    .expect_err("an inactive user is refused by id too");

    let verified = registered(pool, "grant-verified", true).await;
    run(
        &setup,
        &single(&target.id, &verified.email, GrantLevel::View),
    )
    .await
    .expect("a verified address resolves");
    assert_eq!(
        held(&setup, &target.id, &verified.id).await,
        [AccessLevel::View]
    );
}

#[test]
fn only_view_comment_and_edit_parse_as_a_level() {
    let parsed = |level: &str| {
        Harness::try_parse_from(["grant", "--level", level]).map(|harness| harness.args.level)
    };
    assert_eq!(parsed("view").ok().flatten(), Some(GrantLevel::View));
    assert_eq!(parsed("comment").ok().flatten(), Some(GrantLevel::Comment));
    assert_eq!(parsed("edit").ok().flatten(), Some(GrantLevel::Edit));
    for level in ["share", "own", "manage", "EDIT", ""] {
        assert!(parsed(level).is_err(), "{level} is not a grantable level");
    }
}

fn tsv(lines: &[String]) -> tempfile::NamedTempFile {
    let mut file = tempfile::NamedTempFile::new().expect("temp file");
    for line in lines {
        writeln!(file, "{line}").expect("write line");
    }
    file
}

fn from_file(file: &tempfile::NamedTempFile) -> GrantArgs {
    GrantArgs {
        document: None,
        folder: None,
        to: None,
        level: None,
        from_file: Some(file.path().to_path_buf()),
    }
}

#[tokio::test]
async fn a_batch_with_one_failing_line_fails_and_applies_the_others() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let first = registered(pool, "grant-first", true).await;
    let second = registered(pool, "grant-second", true).await;
    let target = folder(&setup, &owner).await;
    let id = target.id.as_str();
    let file = tsv(&[
        "# target\tkind\tgrantee\tlevel".to_owned(),
        format!("{id}\tfolder\t{}\tcomment", first.id.as_str()),
        format!("{id}\tfolder\t{}\tshare", second.id.as_str()),
        String::new(),
        format!("{id}\tfolder\t{}\tview", second.email),
    ]);

    run(&setup, &from_file(&file))
        .await
        .expect_err("one line failed");
    assert_eq!(
        held(&setup, &target.id, &first.id).await,
        [AccessLevel::Comment]
    );
    assert_eq!(
        held(&setup, &target.id, &second.id).await,
        [AccessLevel::View],
        "the share line failed and the view line applied"
    );
}

#[tokio::test]
async fn a_file_over_the_line_bound_is_refused_before_any_grant() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let reader = registered(pool, "grant-reader", true).await;
    let target = folder(&setup, &owner).await;
    let line = format!(
        "{}\tfolder\t{}\tview",
        target.id.as_str(),
        reader.id.as_str()
    );
    let file = tsv(&vec![line; 10_001]);

    run(&setup, &from_file(&file))
        .await
        .expect_err("too many lines");
    assert!(held(&setup, &target.id, &reader.id).await.is_empty());
}

#[tokio::test]
async fn a_trashed_target_is_refused() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let reader = registered(pool, "grant-reader", true).await;
    let target = folder(&setup, &owner).await;
    assert!(
        setup
            .handles
            .repositories
            .folders
            .soft_delete(&target.id)
            .await
            .expect("trash the folder")
    );

    run(
        &setup,
        &single(&target.id, reader.id.as_str(), GrantLevel::View),
    )
    .await
    .expect_err("a trashed folder takes no grant");
    assert!(held(&setup, &target.id, &reader.id).await.is_empty());
}

#[tokio::test]
async fn a_grant_never_lowers_a_held_level() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let reader = registered(pool, "grant-reader", true).await;
    let target = folder(&setup, &owner).await;

    run(
        &setup,
        &single(&target.id, reader.id.as_str(), GrantLevel::Edit),
    )
    .await
    .expect("edit applies");
    run(
        &setup,
        &single(&target.id, reader.id.as_str(), GrantLevel::View),
    )
    .await
    .expect("a lower level is reported, not an error");
    assert_eq!(
        held(&setup, &target.id, &reader.id).await,
        [AccessLevel::Edit]
    );
}

#[tokio::test]
async fn granting_to_the_owner_is_refused() {
    let setup = setup().await;
    let pool = setup.app.db_pool();
    let owner = registered(pool, "grant-owner", true).await;
    let target = folder(&setup, &owner).await;
    let before = held(&setup, &target.id, &owner.id).await;

    run(
        &setup,
        &single(&target.id, owner.id.as_str(), GrantLevel::View),
    )
    .await
    .expect_err("the owner is never granted a level");
    assert_eq!(held(&setup, &target.id, &owner.id).await, before);
}

#[tokio::test]
async fn a_directory_or_named_pipe_is_refused_before_any_grant() {
    let setup = setup().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let pipe = dir.path().join("grants.fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    for path in [dir.path().to_path_buf(), pipe] {
        let args = GrantArgs {
            document: None,
            folder: None,
            to: None,
            level: None,
            from_file: Some(path.clone()),
        };
        let error = run(&setup, &args).await.expect_err("not a regular file");
        assert!(
            format!("{error:#}").contains("not a regular file"),
            "{path:?}: {error:#}"
        );
    }
}
