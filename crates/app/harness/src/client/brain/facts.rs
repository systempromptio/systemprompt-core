//! Reading the brain: a page of the fact listing, the open fact with its
//! timeline and why-view, and the proposals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::client::FactQuery;

use super::Brain;
use crate::client::screen::brain::{FactDetail, Load};

impl Brain {
    pub(super) async fn load(&self, more: bool) {
        let mut started = None;
        self.cell.update(|state| {
            let after = state.listing.next.clone().filter(|_cursor| more);
            if more && after.is_none() {
                return;
            }
            let generation = state.listing.begin(more);
            started = Some((generation, FactQuery::from((&state.listing.filter, after))));
        });
        let Some((generation, query)) = started else {
            return;
        };
        let page = self
            .context
            .phone()
            .list_facts(&query)
            .await
            .map_err(|error| self.failure(&error));
        self.cell.update(|state| {
            let current = match page {
                Ok(page) => state.listing.apply(generation, page),
                Err(failure) => state.listing.fail(generation, failure),
            };
            if !current {
                tracing::debug!(generation, "a superseded fact page was dropped");
            }
        });
    }

    pub(super) async fn open(&self, id: BrainFactId) {
        self.cell.update(|state| {
            state.listing.selected = Some(id.clone());
            state.detail = Some(FactDetail::loading(id.clone()));
        });
        self.read(&id).await;
    }

    pub(super) async fn read(&self, id: &BrainFactId) {
        let phone = self.context.phone();
        let (fact, timeline, why) = futures::join!(
            phone.read_fact(id),
            phone.fact_timeline(id),
            phone.fact_why(id)
        );
        let fact = fact.map_err(|error| self.failure(&error));
        let timeline = timeline.map_err(|error| self.failure(&error));
        let why = why.map_err(|error| self.failure(&error));
        self.cell.update(|state| {
            if let Some(detail) = state.detail.as_mut().filter(|detail| &detail.id == id) {
                detail.fact = Load::settle(fact);
                detail.timeline = Load::settle(timeline);
                detail.why = Load::settle(why);
            }
        });
    }

    pub(super) async fn load_proposals(&self) {
        self.cell.update(|state| {
            if state.proposals.proposals.ready().is_none() {
                state.proposals.proposals = Load::Loading;
            }
        });
        let proposals = self
            .context
            .phone()
            .list_brain_proposals()
            .await
            .map_err(|error| self.failure(&error));
        self.cell
            .update(|state| state.proposals.proposals = Load::settle(proposals));
    }
}
