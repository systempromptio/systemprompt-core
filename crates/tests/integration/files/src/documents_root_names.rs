use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::models::Document;
use systemprompt_files::documents::service::{CopyRequest, NewFolderRequest};
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::auth::AuthenticatedUser;

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, api_author, create, harness, person, trace, unique,
};

pub(crate) async fn create_named(
    h: &Harness,
    who: &AuthenticatedUser,
    folder: Option<&DocumentFolderId>,
    name: &str,
) -> Result<Document, DocumentsError> {
    let mut request = create("blank-text", folder);
    request.name = name.to_owned();
    h.service
        .create_from_template(who, request, &trace())
        .await
        .map(|(document, _)| document)
}

pub(crate) async fn root_folder(h: &Harness, who: &AuthenticatedUser) -> DocumentFolderId {
    h.service
        .create_folder(
            who,
            NewFolderRequest {
                parent: None,
                name: unique("Folder"),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

#[tokio::test]
async fn a_root_document_name_another_user_holds_is_free_for_the_caller() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-root-owner");
    let stranger = person("doc-root-stranger");
    let theirs = create_named(&h, &owner, None, &unique("Report"))
        .await
        .expect("the owner's root document");

    let mine = create_named(&h, &stranger, None, &theirs.name)
        .await
        .expect("a root document named like one the caller cannot see");

    assert_ne!(theirs.id, mine.id);
    assert_eq!(theirs.name, mine.name);
}

#[tokio::test]
async fn a_root_document_name_the_caller_holds_is_still_taken() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-root-taken");
    let first = create_named(&h, &owner, None, &unique("Report"))
        .await
        .expect("first root document");

    let again = create_named(&h, &owner, None, &first.name)
        .await
        .expect_err("the caller's own root already holds the name");

    assert!(
        matches!(&again, DocumentsError::NameTaken { name } if *name == first.name),
        "{again:?}"
    );
}

#[tokio::test]
async fn renaming_to_another_users_root_document_name_succeeds() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-rename-owner");
    let stranger = person("doc-rename-stranger");
    let theirs = create_named(&h, &owner, None, &unique("Plan"))
        .await
        .expect("the owner's root document");
    let mine = create_named(&h, &stranger, None, &unique("Draft"))
        .await
        .expect("the caller's root document");

    let renamed = h
        .service
        .rename(&stranger, &mine.id, &theirs.name, &trace())
        .await
        .expect("a root name only another user holds is free");

    assert_eq!(renamed.name, theirs.name);
}

#[tokio::test]
async fn document_names_stay_unique_within_one_folder() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-child-owner");
    let folder = root_folder(&h, &owner).await;
    let other = root_folder(&h, &owner).await;
    let first = create_named(&h, &owner, Some(&folder), &unique("Child"))
        .await
        .expect("first child");

    let again = create_named(&h, &owner, Some(&folder), &first.name)
        .await
        .expect_err("a sibling already holds the name");
    let elsewhere = create_named(&h, &owner, Some(&other), &first.name)
        .await
        .expect("another folder's documents are not siblings");

    assert!(
        matches!(again, DocumentsError::NameTaken { .. }),
        "{again:?}"
    );
    assert_eq!(elsewhere.name, first.name);
}

#[tokio::test]
async fn a_root_copy_name_ignores_another_users_root_documents() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-copy-owner");
    let stranger = person("doc-copy-stranger");
    let source = create_named(&h, &owner, None, &unique("Notes"))
        .await
        .expect("source");
    let (stem, extension) = source
        .name
        .split_at(source.name.rfind('.').expect("extension"));
    let copy_name = format!("{stem} (copy){extension}");
    create_named(&h, &stranger, None, &copy_name)
        .await
        .expect("the stranger's root document holding the copy name");

    let (copied, _) = h
        .service
        .copy(
            &owner,
            CopyRequest {
                source: source.id.clone(),
                name: None,
                folder: None,
                author: api_author(),
            },
            &trace(),
        )
        .await
        .expect("copy");

    assert_eq!(copied.name, copy_name);
}
