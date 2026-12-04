use chrono::Utc;
use systemprompt_brain::index::{AliasOwner, AliasRows};
use systemprompt_brain::pipeline::rules::resolve_alias;
use systemprompt_brain::repository::{AliasRepository, SubjectRepository};
use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::SubjectKey;

use crate::harness::Harness;

async fn seed(h: &Harness) -> (SubjectKey, SubjectKey) {
    let exact = SubjectKey::new("page", "guides");
    let aliased = SubjectKey::new("page", "documentation-guides");
    let mut conn = h.pg.acquire().await.expect("conn");
    for subject in [&exact, &aliased] {
        SubjectRepository::ensure(&mut conn, subject, None)
            .await
            .expect("subject");
    }
    let fact = BrainFactId::generate();
    let rows = AliasRows::collect(
        &mut [(
            AliasOwner {
                subject: &aliased,
                fact: &fact,
                updated_at: Utc::now(),
            },
            vec!["guides".to_owned()],
        )]
        .into_iter(),
    );
    AliasRepository::upsert_many(&mut conn, &rows)
        .await
        .expect("alias");
    (exact, aliased)
}

#[tokio::test]
async fn an_exact_known_subject_wins_over_an_alias_of_another_subject() {
    let h = Harness::new("brain_subject_exact_id").await;
    let (exact, _aliased) = seed(&h).await;
    let mut conn = h.pg.acquire().await.expect("conn");

    let resolved = resolve_alias(&mut conn, &exact).await.expect("resolve");

    assert_eq!(resolved, exact);
    drop(conn);
    h.finish().await;
}

#[tokio::test]
async fn an_unknown_id_still_resolves_through_the_alias() {
    let h = Harness::new("brain_subject_alias_unknown").await;
    let (_exact, aliased) = seed(&h).await;
    let mut conn = h.pg.acquire().await.expect("conn");

    let resolved = resolve_alias(&mut conn, &SubjectKey::new("page", "Guides"))
        .await
        .expect("resolve");

    assert_eq!(resolved, aliased);
    drop(conn);
    h.finish().await;
}
