//! An account merge hands the source's root folders to the target. A root
//! folder whose name the target's own root already holds is renamed in the
//! merge's transaction, so the merge, and the source user's deletion with it,
//! completes.

use systemprompt_identifiers::UserId;
use systemprompt_test_fixtures::{DisposableDb, merging_user_service, seed_user_row};

async fn root_folder(pool: &sqlx::PgPool, owner: &UserId, name: &str) -> uuid::Uuid {
    sqlx::query_scalar::<_, uuid::Uuid>(
        "INSERT INTO document_folders (name, owner_user_id, created_by) \
         VALUES ($1, $2, $2) RETURNING id",
    )
    .bind(name)
    .bind(owner.as_str())
    .fetch_one(pool)
    .await
    .expect("seed root folder")
}

async fn folder(pool: &sqlx::PgPool, id: uuid::Uuid) -> (String, String) {
    sqlx::query_as::<_, (String, String)>(
        "SELECT name, owner_user_id FROM document_folders WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .expect("read folder")
}

async fn user_rows(pool: &sqlx::PgPool, id: &UserId) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users WHERE id = $1")
        .bind(id.as_str())
        .fetch_one(pool)
        .await
        .expect("count users")
}

fn pair() -> (UserId, UserId) {
    (
        UserId::new(format!("folder-source-{}", uuid::Uuid::new_v4())),
        UserId::new(format!("folder-target-{}", uuid::Uuid::new_v4())),
    )
}

async fn merge_pair(
    label: &str,
    source: &UserId,
    target: &UserId,
    seed: &[(bool, String)],
) -> Vec<(String, String)> {
    let database = DisposableDb::with_schema(label).await;
    let db = database.test_pool().await;
    let raw = db.write_pool();
    for owner in [source, target] {
        seed_user_row(&db, owner, &format!("{owner}@merge.invalid"))
            .await
            .expect("seed user");
    }
    let mut ids = Vec::with_capacity(seed.len());
    for (from_source, name) in seed {
        let owner = if *from_source { source } else { target };
        ids.push(root_folder(raw.as_ref(), owner, name).await);
    }
    let service = merging_user_service(&db).expect("merging user service");

    service
        .merge_users(source, target)
        .await
        .expect("the merge completes");
    assert_eq!(user_rows(raw.as_ref(), source).await, 0, "source deleted");

    let mut folders = Vec::with_capacity(ids.len());
    for id in ids {
        folders.push(folder(raw.as_ref(), id).await);
    }
    drop(service);
    drop(raw);
    db.write_pool().close().await;
    drop(db);
    database.drop_now().await;
    folders
}

fn owned(name: impl Into<String>, owner: &UserId) -> (String, String) {
    (name.into(), owner.to_string())
}

#[tokio::test]
async fn a_root_folder_without_a_clash_keeps_its_name() {
    let (source, target) = pair();
    let seed = [(true, "Projects".to_owned()), (false, "Notes".to_owned())];

    let folders = merge_pair("folder_handover_no_clash", &source, &target, &seed).await;

    assert_eq!(
        folders,
        [owned("Projects", &target), owned("Notes", &target)]
    );
}

#[tokio::test]
async fn a_clashing_root_folder_is_renamed_and_the_merge_completes() {
    let (source, target) = pair();
    let seed = [
        (true, "Projects".to_owned()),
        (false, "Projects".to_owned()),
    ];

    let folders = merge_pair("folder_handover_clash", &source, &target, &seed).await;

    assert_eq!(
        folders,
        [
            owned(format!("Projects (from {source})"), &target),
            owned("Projects", &target),
        ]
    );
}

#[tokio::test]
async fn two_clashing_root_folders_each_get_a_free_name() {
    let (source, target) = pair();
    let seed = [
        (true, "Projects".to_owned()),
        (true, "Archive".to_owned()),
        (false, "Projects".to_owned()),
        (false, "Archive".to_owned()),
    ];

    let folders = merge_pair("folder_handover_two_clashes", &source, &target, &seed).await;

    assert_eq!(
        folders,
        [
            owned(format!("Projects (from {source})"), &target),
            owned(format!("Archive (from {source})"), &target),
            owned("Projects", &target),
            owned("Archive", &target),
        ]
    );
}

#[tokio::test]
async fn a_renamed_folder_whose_new_name_is_taken_gets_a_numeric_suffix() {
    let (source, target) = pair();
    let seed = [
        (true, "Projects".to_owned()),
        (false, "Projects".to_owned()),
        (false, format!("Projects (from {source})")),
    ];

    let folders = merge_pair("folder_handover_suffix", &source, &target, &seed).await;

    assert_eq!(
        folders,
        [
            owned(format!("Projects (from {source}) (2)"), &target),
            owned("Projects", &target),
            owned(format!("Projects (from {source})"), &target),
        ]
    );
}
