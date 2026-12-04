use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::service::NewFolderRequest;
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::auth::AuthenticatedUser;

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, harness, person, trace, unique,
};

async fn create_named(
    h: &Harness,
    who: &AuthenticatedUser,
    parent: Option<&DocumentFolderId>,
    name: &str,
) -> Result<DocumentFolderId, DocumentsError> {
    h.service
        .create_folder(
            who,
            NewFolderRequest {
                parent: parent.cloned(),
                name: name.to_owned(),
            },
            &trace(),
        )
        .await
        .map(|folder| folder.id)
}

#[tokio::test]
async fn a_root_folder_name_another_user_holds_is_free_for_the_caller() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("root-name-owner");
    let stranger = person("root-name-stranger");
    let name = unique("Projects");

    let theirs = create_named(&h, &owner, None, &name)
        .await
        .expect("the owner's root folder");
    let mine = create_named(&h, &stranger, None, &name)
        .await
        .expect("a root folder named like one the caller cannot see");

    assert_ne!(theirs, mine);
}

#[tokio::test]
async fn a_root_folder_name_the_caller_holds_is_still_taken() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("root-name-taken");
    let name = unique("Projects");
    create_named(&h, &owner, None, &name)
        .await
        .expect("first root folder");

    let again = create_named(&h, &owner, None, &name)
        .await
        .expect_err("the caller's own root already holds the name");

    assert!(
        matches!(&again, DocumentsError::FolderNameTaken { name: taken } if *taken == name),
        "{again:?}"
    );
}

#[tokio::test]
async fn sibling_names_under_one_parent_stay_unique_across_owners() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("child-name-owner");
    let parent = create_named(&h, &owner, None, &unique("Parent"))
        .await
        .expect("parent");
    let name = unique("Child");
    create_named(&h, &owner, Some(&parent), &name)
        .await
        .expect("first child");

    let again = create_named(&h, &owner, Some(&parent), &name)
        .await
        .expect_err("a sibling already holds the name");

    assert!(
        matches!(again, DocumentsError::FolderNameTaken { .. }),
        "{again:?}"
    );
}
