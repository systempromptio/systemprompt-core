use std::sync::Arc;

use systemprompt_documents::mcp::{FolderHandler, FolderInput, ShareHandler, ShareInput};
use systemprompt_extension::mcp::McpToolHandler;
use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_files::documents::DocumentVisibility;
use systemprompt_files::documents::models::GrantTarget;
use systemprompt_identifiers::{DocumentId, TraceId, UserId};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::notifications::SubjectRef;

use crate::documents_mcp_rig::rig;
use crate::documents_mcp_support::{create_text, ctx_for, exec, registered};

fn grant(document: &DocumentId, user: &UserId, level: AccessLevel) -> ShareInput {
    ShareInput {
        document_id: Some(document.clone()),
        folder_id: None,
        subject_kind: Some("user".to_owned()),
        subject_value: Some(user.as_str().to_owned()),
        level: Some(level),
        valid_until: None,
        transfer_to: None,
        revoke_all: false,
        message: None,
    }
}

const fn visible(excerpt_allowed: bool) -> Visibility {
    Visibility::Visible { excerpt_allowed }
}

#[tokio::test]
async fn a_document_is_visible_by_level_and_its_excerpt_from_comment_up() {
    let r = rig(false).await;
    let owner = registered("vis-owner").await;
    let viewer = registered("vis-viewer").await;
    let commenter = registered("vis-commenter").await;
    let stranger = registered("vis-stranger").await;
    let ctx = ctx_for(Some(&owner));
    let (document, _) = create_text(&r.tools, &ctx, "body\n").await;
    let share = ShareHandler { tools: &r.tools };
    for (user, level) in [
        (&viewer, AccessLevel::View),
        (&commenter, AccessLevel::Comment),
    ] {
        share
            .handle(grant(&document, &user.id, level), &ctx, &exec())
            .await
            .expect("share");
    }
    let visibility = DocumentVisibility::new(
        Arc::clone(r.runtime.access()),
        Arc::clone(r.runtime.repositories()),
    );
    let subject = SubjectRef::new("document", document.as_str());

    assert_eq!(visibility.kinds(), &["document", "folder", "comment"]);
    assert_eq!(
        visibility.visible(&subject, &owner.id).await.unwrap(),
        visible(true)
    );
    assert_eq!(
        visibility.visible(&subject, &viewer.id).await.unwrap(),
        visible(false)
    );
    assert_eq!(
        visibility.visible(&subject, &stranger.id).await.unwrap(),
        Visibility::Hidden
    );

    let readers = [
        owner.id.clone(),
        viewer.id.clone(),
        commenter.id.clone(),
        stranger.id.clone(),
    ];
    assert_eq!(
        visibility.visible_many(&subject, &readers).await.unwrap(),
        vec![
            visible(true),
            visible(false),
            visible(true),
            Visibility::Hidden
        ]
    );
}

#[tokio::test]
async fn missing_documents_folders_and_unknown_comments_are_hidden() {
    let r = rig(false).await;
    let owner = registered("vis-hidden").await;
    let visibility = DocumentVisibility::new(
        Arc::clone(r.runtime.access()),
        Arc::clone(r.runtime.repositories()),
    );
    let readers = [owner.id.clone(), UserId::new("someone-else")];

    for subject in [
        SubjectRef::new("document", DocumentId::generate().as_str()),
        SubjectRef::new("folder", "folder-1"),
        SubjectRef::new("comment", uuid::Uuid::new_v4().to_string()),
        SubjectRef::new("other", "x"),
    ] {
        assert_eq!(
            visibility.visible(&subject, &owner.id).await.unwrap(),
            Visibility::Hidden,
            "{subject:?}"
        );
        assert_eq!(
            visibility.visible_many(&subject, &readers).await.unwrap(),
            vec![Visibility::Hidden, Visibility::Hidden],
            "{subject:?}"
        );
    }
}

#[tokio::test]
async fn a_shared_folder_is_visible_to_its_grantee_until_revoked_and_hidden_from_a_stranger() {
    let r = rig(false).await;
    let owner = registered("vis-folder-owner").await;
    let grantee = registered("vis-folder-grantee").await;
    let stranger = registered("vis-folder-stranger").await;
    let ctx = ctx_for(Some(&owner));
    let folder_input: FolderInput = serde_json::from_value(serde_json::json!({
        "action": "create",
        "name": format!("Shared-{}", uuid::Uuid::new_v4().simple()),
    }))
    .expect("folder input");
    let (folder, _) = FolderHandler { tools: &r.tools }
        .handle(folder_input, &ctx, &exec())
        .await
        .expect("folder");
    let (shared, _) = ShareHandler { tools: &r.tools }
        .handle(
            ShareInput {
                document_id: None,
                folder_id: Some(folder.folder_id.clone()),
                subject_kind: Some("user".to_owned()),
                subject_value: Some(grantee.id.as_str().to_owned()),
                level: Some(AccessLevel::View),
                valid_until: None,
                transfer_to: None,
                revoke_all: false,
                message: None,
            },
            &ctx,
            &exec(),
        )
        .await
        .expect("share folder");
    let visibility = DocumentVisibility::new(
        Arc::clone(r.runtime.access()),
        Arc::clone(r.runtime.repositories()),
    );
    let subject = SubjectRef::new("folder", folder.folder_id.as_str());

    assert_eq!(
        visibility.visible(&subject, &grantee.id).await.unwrap(),
        visible(false)
    );
    let readers = [owner.id.clone(), grantee.id.clone(), stranger.id.clone()];
    assert_eq!(
        visibility.visible_many(&subject, &readers).await.unwrap(),
        vec![visible(true), visible(false), Visibility::Hidden]
    );

    let grant_id = shared.grant.expect("folder grant").grant_id;
    r.tools
        .service()
        .revoke(
            &owner,
            &GrantTarget::Folder(folder.folder_id.clone()),
            uuid::Uuid::parse_str(&grant_id).expect("grant id"),
            &TraceId::generate(),
        )
        .await
        .expect("revoke folder grant");
    assert_eq!(
        visibility.visible(&subject, &grantee.id).await.unwrap(),
        Visibility::Hidden,
        "a revoked folder share hides the folder's notices from the former grantee"
    );
    assert_eq!(
        visibility.visible(&subject, &owner.id).await.unwrap(),
        visible(true)
    );
}
