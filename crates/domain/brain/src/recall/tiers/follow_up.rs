//! Follow-up hints: the subjects a conversation's previous turn was
//! about, lent to a message that names none.
//!
//! The previous turn is the principal's latest `brain_recalls` row of
//! the conversation written before the recall's `as_of`, a same-turn
//! skip apart. Its subjects are those of the facts it injected, pinned
//! facts excluded (they are injected whatever the message says), the
//! subject of the most injected facts first, at most `max_subjects`.
//! Each is handed to the subject and linked tiers at the declared weight,
//! under the score an exact alias match takes, and those tiers admit a
//! fact through the same working-set probe and predicate as for a named
//! subject: a hint never reaches a fact the reader could not recall by
//! naming the subject. A turn that injected nothing lends nothing, so a
//! hint does not outlive an unrelated turn.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgPool;
use systemprompt_models::brain::FollowUp;
use systemprompt_traits::RepositoryError;

use super::TierFilter;
use super::matched::MatchedSubjects;

const SAME_TURN_SKIP: &str = "not_new_turn";

#[must_use]
pub fn hinted(subjects: Vec<(String, String)>, weight: f64) -> MatchedSubjects {
    let mut matched = MatchedSubjects::default();
    for (kind, id) in subjects {
        matched.kinds.push(kind);
        matched.ids.push(id);
        matched.scores.push(weight.clamp(0.0, 1.0));
    }
    matched
}

pub async fn resolve(
    pool: &PgPool,
    f: &TierFilter,
    follow_up: &FollowUp,
) -> Result<MatchedSubjects, RepositoryError> {
    let rows = sqlx::query!(
        r#"SELECT f.subject_kind, f.subject_id
           FROM (SELECT injected FROM brain_recalls
                 WHERE principal_user_id = $1 AND gateway_conversation_id = $2
                   AND created_at < $3
                   AND (skipped IS NULL OR skipped <> $5)
                 ORDER BY created_at DESC LIMIT 1) previous
           CROSS JOIN LATERAL jsonb_array_elements(previous.injected) AS injected(fact)
           JOIN brain_facts f ON f.id = injected.fact->>'id'
           WHERE NOT f.pinned
           GROUP BY f.subject_kind, f.subject_id
           ORDER BY count(*) DESC, f.subject_kind, f.subject_id
           LIMIT $4"#,
        f.user as _,
        follow_up.conversation as _,
        f.as_of,
        f.max_subjects,
        SAME_TURN_SKIP,
    )
    .fetch_all(pool)
    .await?;
    Ok(hinted(
        rows.into_iter()
            .map(|row| (row.subject_kind, row.subject_id))
            .collect(),
        follow_up.weight,
    ))
}
