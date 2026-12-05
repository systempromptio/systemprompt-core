use systemprompt_documents::mcp::{PeopleHandler, PeopleInput, ShareHandler, ShareInput};
use systemprompt_documents::refusal::RefusalCode;
use systemprompt_extension::mcp::McpToolHandler;
use systemprompt_models::documents::AccessLevel;

use crate::documents_mcp_rig::code_of;
use crate::documents_mcp_support::{create_text, ctx_for, exec, harness, registered};

fn query(text: &str) -> PeopleInput {
    PeopleInput {
        query: text.to_owned(),
        document_id: None,
        limit: None,
    }
}

#[tokio::test]
async fn a_blank_query_is_refused_as_invalid_params() {
    let h = harness().await;
    let caller = registered("people-blank").await;

    let refused = PeopleHandler { tools: &h.tools }
        .handle(query("   "), &ctx_for(Some(&caller)), &exec())
        .await
        .expect_err("blank query refused");

    assert_eq!(code_of(&refused), RefusalCode::InvalidParams);
}

#[tokio::test]
async fn people_are_found_by_id_with_their_username_and_no_address() {
    let h = harness().await;
    let caller = registered("people-caller").await;
    let target = registered("people-target").await;

    let (found, summary) = PeopleHandler { tools: &h.tools }
        .handle(query(target.id.as_str()), &ctx_for(Some(&caller)), &exec())
        .await
        .expect("search");

    assert_eq!(summary, format!("{} people", found.people.len()));
    let person = found
        .people
        .iter()
        .find(|person| person.user_id == target.id)
        .expect("target listed");
    assert_eq!(person.email.as_deref(), Some(target.id.as_str()));
    assert!(
        !person.email.as_deref().unwrap_or_default().contains('@'),
        "a name search echoes no address: {:?}",
        person.email
    );
    assert_eq!(person.access, None);
}

#[tokio::test]
async fn an_exact_verified_address_finds_its_person_and_echoes_only_that_address() {
    let h = harness().await;
    let caller = registered("people-addr-caller").await;
    let target = registered("people-addr-target").await;
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(target.id.as_str())
        .execute(
            &*systemprompt_test_fixtures::test_db_pool()
                .await
                .write_pool(),
        )
        .await
        .expect("verify address");

    let (found, _) = PeopleHandler { tools: &h.tools }
        .handle(query(&target.email), &ctx_for(Some(&caller)), &exec())
        .await
        .expect("address search");

    assert_eq!(found.people.len(), 1, "{:?}", found.people);
    assert_eq!(found.people[0].user_id, target.id);
    assert_eq!(
        found.people[0].email.as_deref(),
        Some(target.email.as_str())
    );
}

#[tokio::test]
async fn with_a_document_each_match_carries_its_level_there() {
    let h = harness().await;
    let owner = registered("people-owner").await;
    let editor = registered("people-editor").await;
    let ctx = ctx_for(Some(&owner));
    let (document, _) = create_text(&h.tools, &ctx, "body\n").await;
    ShareHandler { tools: &h.tools }
        .handle(
            ShareInput {
                document_id: Some(document.clone()),
                folder_id: None,
                subject_kind: Some("user".to_owned()),
                subject_value: Some(editor.id.as_str().to_owned()),
                level: Some(AccessLevel::Edit),
                valid_until: None,
                transfer_to: None,
                revoke_all: false,
                message: None,
            },
            &ctx,
            &exec(),
        )
        .await
        .expect("share");

    let (found, _) = PeopleHandler { tools: &h.tools }
        .handle(
            PeopleInput {
                query: editor.id.as_str().to_owned(),
                document_id: Some(document),
                limit: Some(5),
            },
            &ctx,
            &exec(),
        )
        .await
        .expect("search on document");

    let person = found
        .people
        .iter()
        .find(|person| person.user_id == editor.id)
        .expect("editor listed");
    assert_eq!(person.access, Some(AccessLevel::Edit));
}
