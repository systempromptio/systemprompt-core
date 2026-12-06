//! Database-backed tests of the brain: outbox capture into revisioned facts,
//! the lifecycle service, the declared plane, recall with source checks, the
//! review and retention jobs, and the `brain-http` route sets. Each test owns
//! a disposable database.

#[cfg(test)]
mod alias_release;
#[cfg(test)]
mod analysis_job;
#[cfg(test)]
mod analysis_store;
#[cfg(test)]
mod capture_ledger;
#[cfg(test)]
mod consumer_batch;
#[cfg(test)]
mod consumer_drain;
#[cfg(test)]
mod consumer_reindex;
#[cfg(test)]
mod dedupe_dispute;
#[cfg(test)]
mod dedupe_unchanged;
#[cfg(test)]
mod disabled;
#[cfg(test)]
mod disputes;
#[cfg(test)]
mod entry_and_edit;
#[cfg(test)]
mod events;
#[cfg(test)]
mod extraction;
#[cfg(test)]
mod fact_index;
#[cfg(test)]
mod fakes;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod index_backlog;
#[cfg(test)]
mod jobs_support;
#[cfg(test)]
mod lifecycle;
#[cfg(test)]
mod mcp_read_tools;
#[cfg(test)]
mod no_filter;
#[cfg(test)]
mod notice_visibility;
#[cfg(test)]
mod outbox_to_fact;
#[cfg(test)]
mod personal_scope;
#[cfg(test)]
mod plane;
#[cfg(test)]
mod plane_interest_owner;
#[cfg(test)]
mod plane_round_trip;
#[cfg(test)]
mod project_admission;
#[cfg(test)]
mod project_scope_topic;
#[cfg(test)]
mod proposals;
#[cfg(test)]
mod proposals_budget;
#[cfg(test)]
mod purge;
#[cfg(test)]
mod read_visibility;
#[cfg(test)]
mod recall_bit_identity;
#[cfg(test)]
mod recall_depth;
#[cfg(test)]
mod recall_determinism;
#[cfg(test)]
mod recall_extension;
#[cfg(test)]
mod recall_extension_admit;
#[cfg(test)]
mod recall_follow_up;
#[cfg(test)]
mod recall_matched_identity;
#[cfg(test)]
mod recall_names;
#[cfg(test)]
mod recall_rerank;
#[cfg(test)]
mod recall_seed;
#[cfg(test)]
mod recall_stale_marker;
#[cfg(test)]
mod recall_support;
#[cfg(test)]
mod recall_tiers;
#[cfg(test)]
mod recall_withheld_as_of;
#[cfg(test)]
mod recall_withheld_equivalence;
#[cfg(test)]
mod recall_working_set;
#[cfg(test)]
mod replay_window;
#[cfg(test)]
mod rescope;
#[cfg(test)]
mod retention;
#[cfg(test)]
mod review_after;
#[cfg(test)]
mod review_job;
#[cfg(test)]
mod round_tombstone;
#[cfg(test)]
mod routes_facts;
#[cfg(test)]
mod routes_govern;
#[cfg(test)]
mod routes_inactive;
#[cfg(test)]
mod routes_recall_block;
#[cfg(test)]
mod routes_views;
#[cfg(test)]
mod seams_discovery;
#[cfg(test)]
mod search_filter;
#[cfg(test)]
mod search_paging;
#[cfg(test)]
mod service_builder;
#[cfg(test)]
mod service_reads;
#[cfg(test)]
mod session_pathway;
#[cfg(test)]
mod stale;
#[cfg(test)]
mod stale_working_set;
#[cfg(test)]
mod subject_exact_id;
#[cfg(test)]
mod subject_links;
#[cfg(test)]
mod subjects_aliases;
#[cfg(test)]
mod usage_job;
#[cfg(test)]
mod withheld;
#[cfg(test)]
mod working_set;

#[cfg(test)]
pub(crate) fn purge_plan() -> systemprompt_extension::AdmittedPurge {
    let admitted = systemprompt_test_fixtures::schema_admitted().expect("the core members admit");
    systemprompt_extension::AdmittedPurge::of(admitted.built()).expect("the core purge plan admits")
}
