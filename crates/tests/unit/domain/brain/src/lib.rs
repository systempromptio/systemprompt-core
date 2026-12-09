//! Unit tests for the pure parts of `systemprompt_brain`: the mapping from
//! each fact change to the revision it records, the row builders the
//! repository tests share, the `brain` config plane (file side pure, apply
//! round trip against the test database in `plane_db`), the recall stages
//! (fusion, visibility, the reranker merge rule, budget fill, same-turn
//! reuse), outcome citation
//! scanning (recorded against the test database in `outcomes_db`), lifecycle
//! authority, the capture pipeline's pure stages (composite filter, dedupe
//! decision, schema validator, importance formula, extraction schema and
//! parser), the analyses' threshold decisions and proposal dedupe, and the
//! replay diff (dry runs against a disposable database in `replay_db`).

#[cfg(test)]
mod analyses_bloat;
#[cfg(test)]
mod authority;
#[cfg(test)]
mod change;
#[cfg(test)]
mod defaults_importance;
#[cfg(test)]
mod defaults_validator;
#[cfg(test)]
mod error_transient;
#[cfg(test)]
mod failure_reason;
#[cfg(test)]
mod field_edit;
#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod graph_use_db;
#[cfg(test)]
mod index_aliases;
#[cfg(test)]
mod index_batch;
#[cfg(test)]
mod jobs_consolidate;
#[cfg(test)]
mod model_schema;
#[cfg(test)]
mod notice_visibility_cell;
#[cfg(test)]
mod outcomes_cited;
#[cfg(test)]
mod outcomes_db;
#[cfg(test)]
mod pipeline_dedupe;
#[cfg(test)]
mod pipeline_filter;
#[cfg(test)]
mod pipeline_fixtures;
#[cfg(test)]
mod pipeline_round;
#[cfg(test)]
mod pipeline_rules;
#[cfg(test)]
mod plane;
#[cfg(test)]
mod plane_db;
#[cfg(test)]
mod plane_repository;
#[cfg(test)]
mod recall_admit;
#[cfg(test)]
mod recall_agent_db;
#[cfg(test)]
mod recall_budget;
#[cfg(test)]
mod recall_budget_fill;
#[cfg(test)]
mod recall_budget_signal;
#[cfg(test)]
mod recall_budget_usage;
#[cfg(test)]
mod recall_fakes;
#[cfg(test)]
mod recall_fixtures;
#[cfg(test)]
mod recall_follow_up;
#[cfg(test)]
mod recall_fusion;
#[cfg(test)]
mod recall_held;
#[cfg(test)]
mod recall_introduce;
#[cfg(test)]
mod recall_limits;
#[cfg(test)]
mod recall_matched_lookup;
#[cfg(test)]
mod recall_rerank;
#[cfg(test)]
mod recall_reuse;
#[cfg(test)]
mod recall_search_plan;
#[cfg(test)]
mod recall_signal;
#[cfg(test)]
mod recall_subscribed;
#[cfg(test)]
mod recall_synonyms;
#[cfg(test)]
mod recall_visible;
#[cfg(test)]
mod recall_visible_held;
#[cfg(test)]
mod recall_visible_memo;
#[cfg(test)]
mod recall_visible_user_scope;
#[cfg(test)]
mod replay_db;
#[cfg(test)]
mod replay_diff;
#[cfg(test)]
mod replay_overlay;
#[cfg(test)]
mod scope_rule_parity;
#[cfg(test)]
mod service_kind_view;
#[cfg(test)]
mod service_provenance;
#[cfg(test)]
mod subscription_models;
#[cfg(test)]
mod subscription_view;
#[cfg(test)]
mod topic_subscribers;
#[cfg(test)]
mod usage_rates;
#[cfg(test)]
mod usage_sources;
#[cfg(test)]
mod usage_stats;
#[cfg(test)]
mod visible_sources;
