//! Integration tests for the `systemprompt-files` crate.
//!
//! `DATABASE_URL` must point at a Postgres instance with the full
//! systemprompt-core schema applied (run `systemprompt-test-migrate` first).

#[cfg(test)]
mod bootstrap;
#[cfg(test)]
mod config_paths;
#[cfg(test)]
mod documents_access_requests;
#[cfg(test)]
mod documents_agent_access;
#[cfg(test)]
mod documents_agent_caps;
#[cfg(test)]
mod documents_agent_content;
#[cfg(test)]
mod documents_agent_context;
#[cfg(test)]
mod documents_agent_fixture;
#[cfg(test)]
mod documents_agent_moves;
#[cfg(test)]
mod documents_agent_refusal_audit;
#[cfg(test)]
mod documents_agent_rewrites;
#[cfg(test)]
mod documents_agent_rules;
#[cfg(test)]
mod documents_agent_visibility;
#[cfg(test)]
mod documents_blob_store;
#[cfg(test)]
mod documents_brain_facts;
#[cfg(test)]
mod documents_capture_reemit;
#[cfg(test)]
mod documents_capture_reemit_fixture;
#[cfg(test)]
mod documents_collab;
#[cfg(test)]
mod documents_collab_anchor_views;
#[cfg(test)]
mod documents_collab_awareness;
#[cfg(test)]
mod documents_collab_follow_structured;
#[cfg(test)]
mod documents_collab_images;
#[cfg(test)]
mod documents_collab_lease_busy;
#[cfg(test)]
mod documents_collab_live_fixture;
#[cfg(test)]
mod documents_collab_live_image_provenance;
#[cfg(test)]
mod documents_collab_live_ops;
#[cfg(test)]
mod documents_collab_live_structured;
#[cfg(test)]
mod documents_collab_owner;
#[cfg(test)]
mod documents_collab_replicas;
#[cfg(test)]
mod documents_collab_settle;
#[cfg(test)]
mod documents_collab_timer;
#[cfg(test)]
mod documents_combined_update;
#[cfg(test)]
mod documents_comments;
#[cfg(test)]
mod documents_comments_cells;
#[cfg(test)]
mod documents_comments_export;
#[cfg(test)]
mod documents_comments_refusals;
#[cfg(test)]
mod documents_comments_reopen;
#[cfg(test)]
mod documents_comments_v2;
#[cfg(test)]
mod documents_commit_race;
#[cfg(test)]
mod documents_create_content;
#[cfg(test)]
mod documents_create_content_settings;
#[cfg(test)]
mod documents_drive_feed_order;
#[cfg(test)]
mod documents_drive_hint;
#[cfg(test)]
mod documents_drive_paths;
#[cfg(test)]
mod documents_engine_review;
#[cfg(test)]
mod documents_feed_delivery;
#[cfg(test)]
mod documents_folder_ids;
#[cfg(test)]
mod documents_folder_reconcile;
#[cfg(test)]
mod documents_folder_root_names;
#[cfg(test)]
mod documents_folders;
#[cfg(test)]
mod documents_foreign_lock;
#[cfg(test)]
mod documents_inherit_grants;
#[cfg(test)]
mod documents_jobs_run;
#[cfg(test)]
mod documents_landed_mentions;
#[cfg(test)]
mod documents_lifecycle;
#[cfg(test)]
mod documents_listing;
#[cfg(test)]
mod documents_listing_context;
#[cfg(test)]
mod documents_listing_scale;
#[cfg(test)]
mod documents_listing_subtree;
#[cfg(test)]
mod documents_markdown_block_ids;
#[cfg(test)]
mod documents_markdown_parity;
#[cfg(test)]
mod documents_media_admit;
#[cfg(test)]
mod documents_media_backfill;
#[cfg(test)]
mod documents_media_export_caps;
#[cfg(test)]
mod documents_media_provenance;
#[cfg(test)]
mod documents_media_read;
#[cfg(test)]
mod documents_node_ids_backfill;
#[cfg(test)]
mod documents_notice_policy;
#[cfg(test)]
mod documents_notification_facts;
#[cfg(test)]
mod documents_pdf_images;
#[cfg(test)]
mod documents_pdf_picture_budget;
#[cfg(test)]
mod documents_pdf_render;
#[cfg(test)]
mod documents_project_membership;
#[cfg(test)]
mod documents_proposal_notice;
#[cfg(test)]
mod documents_proposals;
#[cfg(test)]
mod documents_proposals_review;
#[cfg(test)]
mod documents_read_pool_lag;
#[cfg(test)]
mod documents_reads;
#[cfg(test)]
mod documents_repository;
#[cfg(test)]
mod documents_repository_any;
#[cfg(test)]
mod documents_revision_engine;
#[cfg(test)]
mod documents_root_name_moves;
#[cfg(test)]
mod documents_root_names;
#[cfg(test)]
mod documents_search_cap;
#[cfg(test)]
mod documents_search_config;
#[cfg(test)]
mod documents_search_forms;
#[cfg(test)]
mod documents_search_visibility;
#[cfg(test)]
mod documents_self_mentions;
#[cfg(test)]
mod documents_service;
#[cfg(test)]
mod documents_service_drive;
#[cfg(test)]
mod documents_service_fixture;
#[cfg(test)]
mod documents_shared_editing;
#[cfg(test)]
mod documents_sharing_audit;
#[cfg(test)]
mod documents_sharing_guards;
#[cfg(test)]
mod documents_sharing_hardening;
#[cfg(test)]
mod documents_sharing_review;
#[cfg(test)]
mod documents_sharing_revoke;
#[cfg(test)]
mod documents_upload_cleanup;
#[cfg(test)]
mod documents_upload_contract;
#[cfg(test)]
mod documents_write_acks;
#[cfg(test)]
mod file_ingestion;
#[cfg(test)]
mod issues;
#[cfg(test)]
mod owner_scoped_reads;
#[cfg(test)]
mod repository;
#[cfg(test)]
mod services;
#[cfg(test)]
mod upload_service;
#[cfg(test)]
mod uploads_account_lock;
#[cfg(test)]
mod uploads_admission;
#[cfg(test)]
mod uploads_blob_reads;
#[cfg(test)]
mod uploads_dedupe;
#[cfg(test)]
mod uploads_expiry_job;
#[cfg(test)]
mod uploads_lifecycle_repo;
#[cfg(test)]
mod uploads_rig;
#[cfg(test)]
mod uploads_safety_directory;
#[cfg(test)]
mod uploads_safety_image;
#[cfg(test)]
mod uploads_safety_office;
#[cfg(test)]
mod uploads_safety_office_scan;
#[cfg(test)]
mod uploads_safety_svg;
#[cfg(test)]
mod uploads_service_flow;
