//! The recall receipts read back. A caller lists their own recalls; only an
//! admin lists every principal's. One receipt is readable by its principal
//! and by an admin, and to anyone else it does not exist. An injected
//! fact's kind and statement are given only when the reader may see the
//! fact now, and the rendered block (the text the model was sent) only
//! when the reader may see every fact it carries now and each is still in
//! a status recall injects (confirmed, proposed or stale): a block is one
//! string, so one fact since retired, superseded, disputed, erased, moved
//! or hidden withholds all of it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_identifiers::{BrainFactId, BrainRecallId};
use systemprompt_models::brain::views::{
    RecallDetail, RecallFactOutcome, RecallPage, RecalledFact, WithheldCount,
};
use systemprompt_models::brain::{CITED_IN_RESPONSE, FactStatus, USER_CORRECTED_FACT};

use super::{BrainCaller, BrainService};
use crate::error::{BrainError, BrainResult};
use crate::models::RowCursor;
use crate::recall::held;
use crate::repository::FactRepository;

fn outcome_of(signals: &[(BrainFactId, String)], id: &BrainFactId) -> RecallFactOutcome {
    let observed = |name: &str| {
        signals
            .iter()
            .any(|(fact, signal)| fact == id && signal == name)
    };
    if observed(USER_CORRECTED_FACT) {
        RecallFactOutcome::Corrected
    } else if observed(CITED_IN_RESPONSE) {
        RecallFactOutcome::Cited
    } else {
        RecallFactOutcome::None
    }
}

const fn recallable(status: FactStatus) -> bool {
    matches!(
        status,
        FactStatus::Confirmed | FactStatus::Proposed | FactStatus::Stale
    )
}

impl BrainService {
    pub async fn recalls(
        &self,
        caller: &BrainCaller,
        mine: bool,
        after: Option<&str>,
        limit: i64,
    ) -> BrainResult<RecallPage> {
        if !mine && !caller.is_admin() {
            return Err(BrainError::Forbidden {
                reason: "only an admin may list every principal's recalls".to_owned(),
            });
        }
        let after = after
            .map(|token| RowCursor::decode(token, &caller.user_id))
            .transpose()?;
        let principal = mine.then_some(&caller.user_id);
        let recalls = self
            .repos
            .recalls
            .list_page(principal, after.as_ref(), limit)
            .await?;
        let full = i64::try_from(recalls.len()).unwrap_or(i64::MAX) >= limit;
        let next = recalls
            .last()
            .filter(|_| full)
            .map(|last| RowCursor::new(last.at, last.id.as_str()).encode(&caller.user_id));
        Ok(RecallPage { recalls, next })
    }

    pub async fn recall(
        &self,
        caller: &BrainCaller,
        id: &BrainRecallId,
    ) -> BrainResult<Option<RecallDetail>> {
        let Some(row) = self.repos.recalls.find_receipt(id).await? else {
            return Ok(None);
        };
        if row.summary.principal_user_id != caller.user_id && !caller.is_admin() {
            return Ok(None);
        }
        let signals = self.repos.recalls.list_signals(id).await?;
        let ids: Vec<BrainFactId> = row.injected.iter().map(|fact| fact.id.clone()).collect();
        let loaded = FactRepository::load(self.repos.read_pool(), &ids).await?;
        let caller = &self.admit_project(caller).await;
        let held = held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
        let visible: HashMap<BrainFactId, _> = self
            .retain_visible(caller, loaded, held)
            .await?
            .into_iter()
            .map(|fact| (fact.id.clone(), fact))
            .collect();
        let ranks: HashMap<&BrainFactId, u32> = row
            .reranked
            .iter()
            .flat_map(|reranked| reranked.ranks.iter())
            .map(|ranked| (&ranked.id, ranked.rank))
            .collect();
        let injected = row
            .injected
            .iter()
            .map(|fact| {
                let seen = visible.get(&fact.id);
                RecalledFact {
                    fact_id: fact.id.clone(),
                    revision: fact.revision,
                    kind: seen.map(|seen| seen.kind.clone()),
                    statement: seen.map(|seen| seen.statement.clone()),
                    rerank: ranks.get(&fact.id).copied(),
                    outcome: outcome_of(&signals, &fact.id),
                }
            })
            .collect();
        let withheld = row
            .withheld
            .iter()
            .map(|(reason, count)| WithheldCount {
                reason: *reason,
                count: *count,
            })
            .collect();
        let whole = row.injected.iter().all(|fact| {
            visible
                .get(&fact.id)
                .is_some_and(|seen| recallable(seen.status))
        });
        Ok(Some(RecallDetail {
            rendered_block: row.rendered_block.filter(|_| whole),
            ai_request_id: row.ai_request_id,
            reranker: row
                .reranked
                .as_ref()
                .map(|reranked| reranked.reranker.clone()),
            recall: row.summary,
            as_of: row.as_of,
            injected,
            withheld,
        }))
    }
}
