//! Markdown ingestion: scans content directories, parses frontmatter, and
//! reconciles each file against the content repository.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod builder;
mod processors;
mod scanner;
pub(crate) mod version;

pub(crate) use scanner::{ParsedFrontmatter, parse_frontmatter};

use crate::error::ContentError;
use crate::models::{
    CreateContentParams, IngestionOptions, IngestionReport, IngestionSource, UpdateContentParams,
};
use crate::repository::ContentRepository;
use std::path::Path;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_identifiers::CategoryId;
use systemprompt_provider_contracts::{Dependencies, FrontmatterContext, FrontmatterProcessor};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestFileResult {
    Created,
    Updated,
    Unchanged,
    Skipped,
    WouldCreate { slug: String },
    WouldUpdate { slug: String },
}

struct IngestCandidate<'a> {
    new_content: &'a crate::models::Content,
    new_hash: String,
    slug: String,
    source: &'a IngestionSource<'a>,
    parsed: &'a ParsedFrontmatter,
}

pub struct IngestionService {
    content_repo: ContentRepository,
    dependencies: Dependencies,
    processors: Vec<Arc<dyn FrontmatterProcessor>>,
}

impl std::fmt::Debug for IngestionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IngestionService")
            .field("content_repo", &self.content_repo)
            .field("processors", &self.processors.len())
            .finish_non_exhaustive()
    }
}

impl IngestionService {
    pub fn new(
        db: &DbPool,
        content_repo: ContentRepository,
        processors: Vec<Arc<dyn FrontmatterProcessor>>,
    ) -> Self {
        Self {
            content_repo,
            dependencies: Dependencies::new().with(Arc::clone(db)),
            processors,
        }
    }

    pub async fn ingest_directory(
        &self,
        path: &Path,
        source: &IngestionSource<'_>,
        options: IngestionOptions,
    ) -> Result<IngestionReport, ContentError> {
        let mut report = IngestionReport::new();

        let scan_result = scanner::scan_markdown_files(path, options.recursive);
        report.files_found = scan_result.files.len() + scan_result.errors.len();
        report.errors.extend(scan_result.errors);
        report.warnings.extend(scan_result.warnings);

        for file_path in scan_result.files {
            match self.ingest_file(&file_path, source, options).await {
                Ok(result) => {
                    report.files_processed += 1;
                    match result {
                        IngestFileResult::WouldCreate { slug } => report.would_create.push(slug),
                        IngestFileResult::WouldUpdate { slug } => report.would_update.push(slug),
                        IngestFileResult::Unchanged => report.unchanged_count += 1,
                        IngestFileResult::Skipped => report.skipped_count += 1,
                        IngestFileResult::Created | IngestFileResult::Updated => {},
                    }
                },
                Err(e) => {
                    report
                        .errors
                        .push(format!("{}: {}", file_path.display(), e));
                },
            }
        }

        Ok(report)
    }

    async fn ingest_file(
        &self,
        path: &Path,
        source: &IngestionSource<'_>,
        options: IngestionOptions,
    ) -> Result<IngestFileResult, ContentError> {
        let markdown_text = tokio::fs::read_to_string(path).await?;
        self.ingest_markdown(&markdown_text, source, options).await
    }

    pub async fn ingest_markdown(
        &self,
        markdown_text: &str,
        source: &IngestionSource<'_>,
        options: IngestionOptions,
    ) -> Result<IngestFileResult, ContentError> {
        let parsed = parse_frontmatter(markdown_text)?;

        let resolved_category_id = match parsed.metadata.category.clone() {
            Some(category) => CategoryId::try_new(category)?,
            None => source.category_id.clone(),
        };

        let new_content = builder::create_content_from_metadata(
            &parsed.metadata,
            &parsed.body,
            source.source_id.clone(),
            resolved_category_id,
        )?;

        let existing_content = self
            .content_repo
            .find_by_source_and_slug(
                &new_content.source_id,
                &new_content.slug,
                &new_content.locale,
            )
            .await?;

        let candidate = IngestCandidate {
            new_content: &new_content,
            new_hash: builder::compute_version_hash(&new_content),
            slug: new_content.slug.clone(),
            source,
            parsed: &parsed,
        };

        match existing_content {
            None => self.ingest_new(candidate, options.dry_run).await,
            Some(existing) => self.ingest_existing(existing, candidate, options).await,
        }
    }

    async fn ingest_new(
        &self,
        candidate: IngestCandidate<'_>,
        dry_run: bool,
    ) -> Result<IngestFileResult, ContentError> {
        let IngestCandidate {
            new_content,
            new_hash,
            slug,
            source,
            parsed,
        } = candidate;
        if dry_run {
            return Ok(IngestFileResult::WouldCreate { slug });
        }
        let params = CreateContentParams::new(
            new_content.slug.clone(),
            new_content.title.clone(),
            new_content.description.clone(),
            new_content.body.clone(),
            new_content.source_id.clone(),
        )
        .with_locale(new_content.locale.clone())
        .with_author(new_content.author.clone())
        .with_published_at(new_content.published_at)
        .with_keywords(new_content.keywords.clone())
        .with_kind(new_content.kind.clone())
        .with_image(new_content.image.clone())
        .with_category_id(new_content.category_id.clone())
        .with_version_hash(new_hash)
        .with_links(new_content.links.0.clone())
        .with_public(new_content.public);

        let created_content = self.content_repo.create(&params).await?;

        let frontmatter = FrontmatterContext::new(
            created_content.id.as_str(),
            &slug,
            source.source_name,
            &parsed.raw_yaml,
            &self.dependencies,
        );
        processors::call_frontmatter_processors(&self.processors, &frontmatter).await;

        Ok(IngestFileResult::Created)
    }

    async fn ingest_existing(
        &self,
        existing: crate::models::Content,
        candidate: IngestCandidate<'_>,
        options: IngestionOptions,
    ) -> Result<IngestFileResult, ContentError> {
        let IngestCandidate {
            new_content,
            new_hash,
            slug,
            source,
            parsed,
        } = candidate;
        if existing.version_hash == new_hash {
            return Ok(IngestFileResult::Unchanged);
        }

        if !options.override_existing {
            return Ok(IngestFileResult::Skipped);
        }

        if options.dry_run {
            return Ok(IngestFileResult::WouldUpdate { slug });
        }

        let update_params = UpdateContentParams::new(
            existing.id.clone(),
            new_content.title.clone(),
            new_content.description.clone(),
            new_content.body.clone(),
        )
        .with_keywords(new_content.keywords.clone())
        .with_image(new_content.image.clone())
        .with_version_hash(new_hash)
        .with_category_id(Some(new_content.category_id.clone()))
        .with_kind(Some(new_content.kind.clone()))
        .with_author(Some(new_content.author.clone()))
        .with_published_at(Some(new_content.published_at))
        .with_links(Some(new_content.links.0.clone()))
        .with_public(parsed.metadata.public);
        self.content_repo.update(&update_params).await?;

        let frontmatter = FrontmatterContext::new(
            existing.id.as_str(),
            &slug,
            source.source_name,
            &parsed.raw_yaml,
            &self.dependencies,
        );
        processors::call_frontmatter_processors(&self.processors, &frontmatter).await;

        Ok(IngestFileResult::Updated)
    }
}
