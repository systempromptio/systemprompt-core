use systemprompt_mcp::McpToolHandler;
use systemprompt_runtime::documents::mcp::{SubjectsHandler, SubjectsInput};
use systemprompt_runtime::documents::refusal::RefusalCode;

use crate::documents_mcp_rig::code_of;
use crate::documents_mcp_support::{ctx_for, exec, harness, registered};

fn subjects(kind: &str, query: Option<&str>) -> SubjectsInput {
    SubjectsInput {
        kind: kind.to_owned(),
        query: query.map(str::to_owned),
        limit: None,
    }
}

#[tokio::test]
async fn roles_are_found_by_value_and_carry_a_display_name() {
    let h = harness().await;
    let caller = registered("subjects-role").await;

    let (found, summary) = SubjectsHandler { tools: &h.tools }
        .handle(
            subjects("role", Some("admin")),
            &ctx_for(Some(&caller)),
            &exec(),
        )
        .await
        .expect("search");

    assert_eq!(found.kind, "role");
    assert!(found.searchable);
    assert_eq!(summary, format!("{} subjects", found.subjects.len()));
    let admin = found
        .subjects
        .iter()
        .find(|subject| subject.value == "admin")
        .expect("admin listed");
    assert_eq!(admin.display_name, "admin");
}

#[tokio::test]
async fn no_query_lists_the_kind_up_to_the_limit() {
    let h = harness().await;
    let caller = registered("subjects-list").await;

    let (found, _) = SubjectsHandler { tools: &h.tools }
        .handle(
            SubjectsInput {
                limit: Some(1),
                ..subjects("role", None)
            },
            &ctx_for(Some(&caller)),
            &exec(),
        )
        .await
        .expect("list");

    assert!(found.searchable);
    assert_eq!(found.subjects.len(), 1);
}

#[tokio::test]
async fn an_unregistered_kind_is_refused() {
    let h = harness().await;
    let caller = registered("subjects-unknown").await;

    let refused = SubjectsHandler { tools: &h.tools }
        .handle(
            subjects("no-such-kind", None),
            &ctx_for(Some(&caller)),
            &exec(),
        )
        .await
        .expect_err("unknown kind refused");

    assert_eq!(code_of(&refused), RefusalCode::InvalidParams);
}
