use systemprompt_files::documents::models::{DocumentFolder, GrantTarget};
use systemprompt_files::documents::service::{NewFolderRequest, ShareRequest};
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::AccessLevel;
use uuid::Uuid;

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, harness, person, trace, unique,
};

async fn folder(
    h: &Harness,
    owner: &AuthenticatedUser,
    parent: Option<&DocumentFolderId>,
) -> DocumentFolder {
    h.service
        .create_folder(
            owner,
            NewFolderRequest {
                parent: parent.cloned(),
                name: unique("project"),
            },
            &trace(),
        )
        .await
        .expect("folder")
}

async fn grant(
    h: &Harness,
    owner: &AuthenticatedUser,
    folder: &DocumentFolderId,
    who: &AuthenticatedUser,
) -> Uuid {
    h.service
        .share(
            owner,
            ShareRequest {
                target: GrantTarget::Folder(folder.clone()),
                subject_kind: "user".to_owned(),
                subject_value: who.id.as_str().to_owned(),
                subject_display: None,
                level: AccessLevel::View,
                valid_until: None,
                message: None,
                via_agent: None,
            },
            &trace(),
        )
        .await
        .expect("share")
        .id
}

async fn levels(
    h: &Harness,
    folder: &DocumentFolder,
    readers: &[&AuthenticatedUser],
) -> Vec<Option<AccessLevel>> {
    let readers: Vec<UserId> = readers.iter().map(|reader| reader.id.clone()).collect();
    h.service
        .access()
        .folder_levels_of(folder, &readers)
        .await
        .expect("folder levels")
}

#[tokio::test]
async fn the_owner_holds_own_and_a_stranger_holds_nothing() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("levels-owner");
    let stranger = person("levels-stranger");
    let project = folder(&h, &owner, None).await;
    assert_eq!(
        levels(&h, &project, &[&owner, &stranger]).await,
        [Some(AccessLevel::Own), None]
    );
}

#[tokio::test]
async fn a_direct_grant_admits_and_the_answers_keep_reader_order() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("levels-direct-owner");
    let granted = person("levels-direct-granted");
    let stranger = person("levels-direct-stranger");
    let project = folder(&h, &owner, None).await;
    grant(&h, &owner, &project.id, &granted).await;
    let got = levels(&h, &project, &[&stranger, &granted]).await;
    assert_eq!(got[0], None, "the stranger holds nothing");
    assert!(got[1].is_some(), "the grantee holds a level: {got:?}");
}

#[tokio::test]
async fn a_grant_on_the_parent_reaches_the_child() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("levels-inherit-owner");
    let reader = person("levels-inherit-reader");
    let parent = folder(&h, &owner, None).await;
    let child = folder(&h, &owner, Some(&parent.id)).await;
    grant(&h, &owner, &parent.id, &reader).await;
    assert!(levels(&h, &child, &[&reader]).await[0].is_some());
}

#[tokio::test]
async fn a_revoked_grant_no_longer_reaches_the_folder() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("levels-revoke-owner");
    let reader = person("levels-revoke-reader");
    let project = folder(&h, &owner, None).await;
    let grant_id = grant(&h, &owner, &project.id, &reader).await;
    assert!(
        levels(&h, &project, &[&reader]).await[0].is_some(),
        "negative control: the grant reaches the folder"
    );
    h.service
        .revoke(
            &owner,
            &GrantTarget::Folder(project.id.clone()),
            grant_id,
            &trace(),
        )
        .await
        .expect("revoke");
    assert_eq!(levels(&h, &project, &[&reader]).await, [None]);
}
