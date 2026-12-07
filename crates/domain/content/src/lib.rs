//! # systemprompt-content
//!
//! Markdown content management, ingestion, search, and link analytics for the
//! systemprompt.io AI governance dashboards. The crate provides:
//!
//! - **Models** — typed [`Content`], [`ContentMetadata`], [`IngestionOptions`],
//!   [`IngestionReport`], [`SearchRequest`], and link-tracking types.
//! - **Repositories** — [`ContentRepository`], [`SearchRepository`],
//!   [`LinkAnalyticsRepository`] backed by Postgres + `sqlx` macros.
//! - **Services** — [`IngestionService`], [`SearchService`],
//!   [`LinkGenerationService`], [`LinkAnalyticsService`], plus a
//!   [`DefaultContentProvider`] for downstream consumers.
//! - **Default providers** — [`DefaultBrandingProvider`],
//!   [`DefaultHomepagePrerenderer`], and [`DefaultListBrandingProvider`] for
//!   site-generation scaffolding.
//! - **Content hooks** — [`ContentSlot`], the contribution point every member
//!   fills with template, page, component, frontmatter, content-data, RSS and
//!   sitemap providers; built into [`ContentHooks`].
//! - **Job entrypoint** — [`execute_content_ingestion`] runs a single ingestion
//!   pass with the built frontmatter processors.
//!
//! ## Feature flags
//!
//! | Feature | Default | Effect |
//! |---------|---------|--------|
//! | _none_  | n/a     | The crate exposes a single feature surface; all modules are compiled unconditionally. The `[package.metadata.docs.rs] all-features = true` setting is retained so future feature additions automatically appear in published docs. |
//!
//! ## Layering
//!
//! `systemprompt-content` is a **domain** crate. It depends downward on
//! `systemprompt-database`, `systemprompt-manifest`, `systemprompt-extension`,
//! `systemprompt-models`, `systemprompt-traits`,
//! `systemprompt-provider-contracts`, `systemprompt-logging`, and
//! `systemprompt-identifiers`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![expect(
    clippy::use_self,
    reason = "explicit type names preferred over Self in this crate's public-facing APIs"
)]

pub(crate) mod branding_provider;
pub(crate) mod config;
pub mod contract;
pub mod error;
pub(crate) mod extension;
pub(crate) mod homepage_prerenderer;
pub(crate) mod html;
pub(crate) mod jobs;
pub(crate) mod list_branding_provider;
pub(crate) mod list_items_renderer;
pub mod models;
pub mod repository;
pub mod services;

pub use branding_provider::{DefaultBrandingProvider, default_branding_provider};
pub use contract::{ContentHooks, ContentSlot, ContentSlotBuilder};
pub use extension::ContentExtension;
pub use homepage_prerenderer::{DefaultHomepagePrerenderer, default_homepage_prerenderer};
pub use list_branding_provider::{DefaultListBrandingProvider, default_list_branding_provider};
pub use list_items_renderer::{ListItemsCardRenderer, default_list_items_renderer};

pub use config::{
    ContentConfigValidated, ContentReady, ContentSourceConfigValidated, LoadStats, ParsedContent,
    ValidationResult,
};
pub use error::{ContentError, ContentParseError, ContentResult};
pub use services::validate_content_metadata;

pub use models::{
    CategoryIdUpdate, Content, ContentMetadata, IngestionOptions, IngestionReport, IngestionSource,
    SearchFilters, SearchRequest, SearchResponse, SearchResult, UpdateContentParams,
};

pub use repository::{
    ContentAudienceReportRepository, ContentFileRepository, ContentPerformance,
    ContentPerformanceUpdate, ContentRepositories, ContentRepository, LinkAnalyticsRepository,
    LinkRepository, PerformanceWindow, SearchRepository,
};

pub use services::{
    DefaultContentProvider, GenerateLinkParams, IngestFileResult, IngestionService,
    LinkAnalyticsService, LinkGenerationService, SearchService,
};

pub use models::{LinkType, TrackClickParams, UtmParams};

pub use jobs::execute_content_ingestion;
