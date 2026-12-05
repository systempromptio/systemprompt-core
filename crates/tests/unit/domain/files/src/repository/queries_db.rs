//! DB-backed `FileRepository` query methods: AI-image listing, `list_all`,
//! `update_metadata`, and `search_by_path`, each on uniquely-tagged rows.

use chrono::Utc;
use systemprompt_files::{
    File, FileAdminReadsService, FileChecksums, FileMetadata, FileRepository,
};
use systemprompt_identifiers::{FileId, UserId};
use systemprompt_security::authz::AdminAuthority;
use systemprompt_test_fixtures::test_db_pool;

fn file_row(tag: &str, ai_content: bool, user: Option<&UserId>) -> File {
    let id = uuid::Uuid::new_v4();
    let now = Utc::now();
    File {
        id: FileId::from_uuid(id),
        path: format!("/storage/{tag}/{id}.png"),
        public_url: format!("/files/{tag}/{id}.png"),
        mime_type: "image/png".to_owned(),
        size_bytes: Some(5),
        ai_content,
        metadata: sqlx::types::Json(FileMetadata::default()),
        user_id: user.cloned(),
        session_id: None,
        trace_id: None,
        context_id: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    }
}

#[tokio::test]
async fn list_ai_images_includes_inserted_ai_rows() {
    let db = test_db_pool().await;
    let repo = FileRepository::new(&db);
    let tag = format!("ai-list-{}", uuid::Uuid::new_v4().simple());
    let user = UserId::new(format!("u-{tag}"));

    let ai = file_row(&tag, true, Some(&user));
    let plain = file_row(&tag, false, Some(&user));
    repo.insert_file(&ai).await.expect("insert ai");
    repo.insert_file(&plain).await.expect("insert plain");

    let global = FileAdminReadsService::new(repo.clone())
        .list_ai_images(&AdminAuthority::__from_operator(), 1000, 0)
        .await
        .expect("list global");
    assert!(global.iter().any(|f| f.id == ai.id));
    assert!(
        !global.iter().any(|f| f.id == plain.id),
        "non-AI rows excluded from AI listing"
    );

    let by_user = repo
        .list_ai_images_by_user(&user, 10, 0)
        .await
        .expect("list by user");
    assert_eq!(by_user.len(), 1);
    assert_eq!(by_user[0].id, ai.id);
    assert_eq!(by_user[0].path, ai.path);

    repo.delete(&ai.id.clone()).await.expect("cleanup ai");
    repo.delete(&plain.id.clone()).await.expect("cleanup plain");
}

#[tokio::test]
async fn list_all_and_search_by_path_return_tagged_rows() {
    let db = test_db_pool().await;
    let repo = FileRepository::new(&db);
    let tag = format!("query-{}", uuid::Uuid::new_v4().simple());

    let file = file_row(&tag, false, None);
    repo.insert_file(&file).await.expect("insert");

    let all = FileAdminReadsService::new(repo.clone())
        .list_all(&AdminAuthority::__from_operator(), 1000, 0)
        .await
        .expect("list_all");
    assert!(all.iter().any(|f| f.id == file.id));

    let matches = FileAdminReadsService::new(repo.clone())
        .search_by_path(&AdminAuthority::__from_operator(), &tag, 10)
        .await
        .expect("search");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id, file.id);
    assert_eq!(matches[0].path, file.path);

    let no_matches = FileAdminReadsService::new(repo.clone())
        .search_by_path(
            &AdminAuthority::__from_operator(),
            &format!("{tag}-missing"),
            10,
        )
        .await
        .expect("search miss");
    assert!(no_matches.is_empty());

    repo.delete(&file.id.clone()).await.expect("cleanup");
}

#[tokio::test]
async fn update_metadata_persists_new_checksums() {
    let db = test_db_pool().await;
    let repo = FileRepository::new(&db);
    let tag = format!("meta-{}", uuid::Uuid::new_v4().simple());

    let file = file_row(&tag, false, None);
    repo.insert_file(&file).await.expect("insert");
    let file_id = file.id.clone();

    let metadata =
        FileMetadata::new().with_checksums(FileChecksums::new().with_sha256("abc123def456"));
    repo.update_metadata(&file_id, &metadata)
        .await
        .expect("update metadata");

    let row = repo
        .find_by_id(&file_id)
        .await
        .expect("find")
        .expect("row present");
    assert_eq!(
        row.metadata
            .0
            .checksums
            .as_ref()
            .and_then(|c| c.sha256.as_deref()),
        Some("abc123def456")
    );

    repo.delete(&file_id).await.expect("cleanup");
}

#[tokio::test]
async fn get_stats_snapshot_is_internally_consistent() {
    let db = test_db_pool().await;
    let repo = FileRepository::new(&db);
    let tag = format!("stats-{}", uuid::Uuid::new_v4().simple());

    let file = file_row(&tag, true, None);
    repo.insert_file(&file).await.expect("insert");

    let after = FileAdminReadsService::new(repo.clone())
        .get_stats(&AdminAuthority::__from_operator())
        .await
        .expect("stats after");
    // Sibling test processes insert and delete rows concurrently, so only
    // lower bounds and the per-snapshot categorical identity are stable.
    assert!(after.total_files >= 1);
    assert!(after.image_count >= 1);
    assert!(after.ai_images_count >= 1);
    assert!(after.total_size_bytes >= 5);
    assert_eq!(
        after.other_count,
        (after.total_files
            - after.image_count
            - after.document_count
            - after.audio_count
            - after.video_count)
            .max(0)
    );
    assert_eq!(
        after.other_size_bytes,
        (after.total_size_bytes
            - after.image_size_bytes
            - after.document_size_bytes
            - after.audio_size_bytes
            - after.video_size_bytes)
            .max(0)
    );

    repo.delete(&file.id.clone()).await.expect("cleanup");
}
