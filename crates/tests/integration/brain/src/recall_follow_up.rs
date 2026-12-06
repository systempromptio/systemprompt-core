use chrono::Utc;
use systemprompt_brain::recall::BrainRecallStore;
use systemprompt_extension::brain::{
    FactRecallSource, MemoryRecall, RecallConversation, RecallOutcome, RecallReceipt, SkipReason,
};
use systemprompt_identifiers::{AiRequestId, GatewayConversationId};
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{FollowUp, RecallCtx, RecallQuery, ScopeLevel};

use crate::harness::{Harness, Setup};
use crate::recall_seed::{HINTS, PROJECT, seed};
use crate::recall_support::{injected, principal, request};

const FOLLOW_UP: &str = "and what else should I know?";

fn conversation(id: &str) -> GatewayConversationId {
    GatewayConversationId::try_new(id).expect("conversation")
}

#[tokio::test]
async fn a_message_that_names_nothing_reads_the_previous_turns_subjects() {
    let h = Harness::with("brain_recall_follow_up", Setup::confirming()).await;
    let seeded = seed(&h).await;
    let service = h.recall();
    let store = BrainRecallStore::new((*h.repos).clone(), h.profile.recall.stale);
    let talk = conversation("ctx_0123456789abcdef");
    let mut first = request(principal(&seeded.reader, Some(PROJECT)), HINTS);
    first.conversation = RecallConversation {
        gateway_conversation_id: Some(talk.clone()),
        ..RecallConversation::default()
    };
    let outcome = service.recall(&first).await.expect("new turn");
    assert!(injected(&outcome).is_some(), "the first turn injects");
    service
        .record(&RecallReceipt::new(
            &first,
            AiRequestId::generate(),
            outcome,
        ))
        .await
        .expect("record");

    let ctx = RecallCtx::new(seeded.reader.clone(), RequestActor::Human, Utc::now())
        .with_project(PROJECT)
        .with_scopes(ScopeLevel::ALL.to_vec())
        .with_held_keys(vec![
            "org".to_owned(),
            format!("project:{PROJECT}"),
            format!("user:{}", seeded.reader),
        ]);
    let plain = RecallQuery::new(FOLLOW_UP.to_owned(), 20);
    let tiers = store.tier_ids(&plain, &ctx, 20).await.expect("tier ids");
    assert!(tiers[1].ids.is_empty(), "no hint without a follow-up");

    let mut hinted = plain.clone();
    hinted.follow_up = Some(FollowUp {
        conversation: talk.clone(),
        weight: 0.5,
    });
    let tiers = store.tier_ids(&hinted, &ctx, 20).await.expect("tier ids");
    assert!(
        tiers[1].ids.contains(&seeded.subject),
        "the previous turn's subject is read: {:?}",
        tiers[1].ids
    );
    for id in &seeded.excluded {
        assert!(!tiers[1].ids.contains(id), "excluded {id} was hinted");
    }

    let mut elsewhere = plain.clone();
    elsewhere.follow_up = Some(FollowUp {
        conversation: conversation("ctx_fedcba9876543210"),
        weight: 0.5,
    });
    let tiers = store
        .tier_ids(&elsewhere, &ctx, 20)
        .await
        .expect("tier ids");
    assert!(
        tiers[1].ids.is_empty(),
        "another conversation lends nothing"
    );

    let other = h.user("other", &[]).await;
    let theirs = RecallCtx::new(other.clone(), RequestActor::Human, Utc::now())
        .with_project(PROJECT)
        .with_scopes(ScopeLevel::ALL.to_vec())
        .with_held_keys(vec![
            "org".to_owned(),
            format!("project:{PROJECT}"),
            format!("user:{other}"),
        ]);
    let tiers = store
        .tier_ids(&hinted, &theirs, 20)
        .await
        .expect("tier ids");
    assert!(
        tiers[1].ids.is_empty(),
        "another principal's turn in the same conversation lends nothing: {:?}",
        tiers[1].ids
    );

    let mut unrelated = first.clone().with_subject_hints(FOLLOW_UP);
    unrelated.conversation.gateway_conversation_id = Some(talk.clone());
    service
        .record(&RecallReceipt::new(
            &unrelated,
            AiRequestId::generate(),
            RecallOutcome::Skipped {
                reason: SkipReason::NoFacts,
            },
        ))
        .await
        .expect("record");
    let later = RecallCtx::new(seeded.reader.clone(), RequestActor::Human, Utc::now())
        .with_project(PROJECT)
        .with_scopes(ScopeLevel::ALL.to_vec())
        .with_held_keys(ctx.held_keys.clone());
    let tiers = store.tier_ids(&hinted, &later, 20).await.expect("tier ids");
    assert!(
        tiers[1].ids.is_empty(),
        "a turn that injected nothing ends the hint"
    );
    h.finish().await;
}
