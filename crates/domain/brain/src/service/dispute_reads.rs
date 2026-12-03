//! The disputes a caller may see: those raised against a fact the caller
//! passes the per-fact visibility check for, newest first, in keyset pages
//! that keep reading until full, the listing ends, or `MAX_PASSES` batches
//! were read, when the page may be short and carries the cursor of the last
//! row read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_models::brain::views::{DisputePage, DisputeState, DisputeView};

use super::reads::MAX_PASSES;
use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::models::{DisputeStatus, RowCursor};
use crate::recall::held;
use crate::repository::FactRepository;

const fn ledger_status(state: DisputeState) -> DisputeStatus {
    match state {
        DisputeState::Open => DisputeStatus::Open,
        DisputeState::Resolved => DisputeStatus::Resolved,
    }
}

impl BrainService {
    pub async fn disputes(
        &self,
        caller: &BrainCaller,
        status: Option<DisputeState>,
        after: Option<&str>,
        limit: i64,
    ) -> BrainResult<DisputePage> {
        let want = usize::try_from(limit).unwrap_or(0);
        let mut disputes = Vec::with_capacity(want);
        if want == 0 {
            return Ok(DisputePage {
                disputes,
                next: None,
            });
        }
        let mut after = after
            .map(|token| RowCursor::decode(token, &caller.user_id))
            .transpose()?;
        let held = held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
        let status = status.map(ledger_status);
        let mut passes = 0;
        loop {
            passes += 1;
            let rows = self
                .repos
                .disputes
                .list_page(status, after.as_ref(), limit)
                .await?;
            let exhausted = rows.len() < want;
            let Some(last) = rows
                .last()
                .map(|row| RowCursor::new(row.opened_at, row.id.as_str()))
            else {
                return Ok(DisputePage {
                    disputes,
                    next: None,
                });
            };
            let ids: Vec<_> = rows.iter().map(|row| row.fact_id.clone()).collect();
            let loaded = FactRepository::load(self.repos.read_pool(), &ids).await?;
            let visible: HashMap<_, _> = self
                .retain_visible(caller, loaded, held.clone())
                .await?
                .into_iter()
                .map(|fact| (fact.id.clone(), fact))
                .collect();
            for row in rows {
                let Some(fact) = visible.get(&row.fact_id) else {
                    continue;
                };
                let at = RowCursor::new(row.opened_at, row.id.as_str());
                disputes.push(DisputeView {
                    id: row.id,
                    fact_statement: fact.statement.clone(),
                    fact_kind: fact.kind.clone(),
                    fact_id: row.fact_id,
                    reason: row.reason,
                    candidate: Some(row.candidate),
                    similarity: row.similarity,
                    status: if row.status == DisputeStatus::Resolved.as_str() {
                        DisputeState::Resolved
                    } else {
                        DisputeState::Open
                    },
                    resolution: row.resolution,
                    opened_at: row.opened_at,
                    resolved_by: row.resolved_by,
                    resolved_at: row.resolved_at,
                });
                if disputes.len() == want {
                    let next = (!(exhausted && at == last)).then(|| at.encode(&caller.user_id));
                    return Ok(DisputePage { disputes, next });
                }
            }
            if exhausted {
                return Ok(DisputePage {
                    disputes,
                    next: None,
                });
            }
            if passes == MAX_PASSES {
                let next = Some(last.encode(&caller.user_id));
                return Ok(DisputePage { disputes, next });
            }
            after = Some(last);
        }
    }
}
