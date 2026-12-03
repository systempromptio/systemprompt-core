//! Build `sitemap.xml` (and a sitemap index when the URL count exceeds the
//! 50 000 URL limit) from configured content sources and the static URLs of
//! every sitemap provider in the content hooks, deduplicated by `loc`: the
//! first entry for a `loc` wins, so a configured source's URL outranks a
//! provider's, and an earlier provider's outranks a later one's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use systemprompt_config::paths::AppPaths;
use systemprompt_content::{ContentHooks, ContentRepository};

use systemprompt_manifest::{ConfigView, WebConfig};
use systemprompt_models::{ContentConfigRaw, ContentSourceConfigRaw};
use systemprompt_provider_contracts::SitemapUrlEntry;
use tokio::fs;

use super::database_urls::{FetchParams, fetch_urls_from_database};
use super::xml::{SitemapUrl, SitemapUrlAlternate, build_sitemap_index, build_sitemap_xml};
use crate::error::{GeneratorResult as Result, PublishError};
use crate::templates::load_web_config;

const MAX_URLS_PER_SITEMAP: usize = 50_000;

struct SitemapContext {
    config: ContentConfigRaw,
    web_config: WebConfig,
    content_repo: ContentRepository,
    base_url: String,
    web_dir: std::path::PathBuf,
}

pub async fn generate_sitemap(
    content_repo: ContentRepository,
    config: &ConfigView,
    paths: &AppPaths,
    hooks: &ContentHooks,
) -> Result<()> {
    let ctx = load_sitemap_context(content_repo, config, paths).await?;
    let urls = collect_sitemap_urls(&ctx, hooks).await?;
    write_sitemap_files(&ctx.web_dir, &urls, &ctx.base_url).await?;
    tracing::debug!(url_count = urls.len(), "Sitemap generation completed");
    Ok(())
}

async fn load_sitemap_context(
    content_repo: ContentRepository,
    config: &ConfigView,
    paths: &AppPaths,
) -> Result<SitemapContext> {
    let config_path = paths.system().content_config();

    let yaml_content = fs::read_to_string(&config_path).await.map_err(|source| {
        PublishError::ContentConfigRead {
            path: config_path.to_path_buf(),
            source,
        }
    })?;

    let content_config: ContentConfigRaw =
        serde_yaml::from_str(&yaml_content).map_err(|source| PublishError::ContentConfigParse {
            path: config_path.to_path_buf(),
            source,
        })?;

    let web_config = load_web_config(Path::new(&config.web_config_path), paths).await?;

    let web_dir = paths.web().dist().to_path_buf();
    let base_url = config.api_external_url.clone();

    tracing::debug!(base_url = %base_url, "Using base URL");

    Ok(SitemapContext {
        config: content_config,
        web_config,
        content_repo,
        base_url,
        web_dir,
    })
}

async fn collect_sitemap_urls(
    ctx: &SitemapContext,
    hooks: &ContentHooks,
) -> Result<Vec<SitemapUrl>> {
    let mut all_urls = Vec::new();

    for (source_name, source) in &ctx.config.content_sources {
        let urls = collect_source_urls(ctx, source_name, source).await?;
        all_urls.extend(urls);
    }

    all_urls.extend(
        hooks
            .sitemap_providers()
            .iter()
            .flat_map(|provider| provider.static_urls(&ctx.base_url))
            .map(provider_url),
    );

    let mut seen = HashSet::new();
    all_urls.retain(|url| seen.insert(url.loc.clone()));
    Ok(all_urls)
}

fn provider_url(entry: SitemapUrlEntry) -> SitemapUrl {
    SitemapUrl {
        loc: entry.loc,
        lastmod: entry.lastmod,
        changefreq: entry.changefreq,
        priority: entry.priority,
        alternates: entry
            .alternates
            .into_iter()
            .map(|alt| SitemapUrlAlternate {
                hreflang: alt.hreflang.to_string(),
                href: alt.href,
            })
            .collect(),
    }
}

async fn collect_source_urls(
    ctx: &SitemapContext,
    source_name: &str,
    source: &ContentSourceConfigRaw,
) -> Result<Vec<SitemapUrl>> {
    let Some(sitemap_config) = get_enabled_sitemap_config(source) else {
        return Ok(Vec::new());
    };

    tracing::debug!(source = %source_name, "Processing source");

    let mut urls = fetch_urls_from_database(FetchParams {
        content_repo: &ctx.content_repo,
        web_config: &ctx.web_config,
        source_id: &source.source_id,
        url_pattern: &sitemap_config.url_pattern,
        priority: sitemap_config.priority,
        changefreq: &sitemap_config.changefreq,
        base_url: &ctx.base_url,
    })
    .await
    .map_err(|e| PublishError::fetch_failed(source_name, e))?;

    urls.extend(build_parent_urls(
        sitemap_config,
        &ctx.web_config,
        &ctx.base_url,
    ));
    Ok(urls)
}

fn get_enabled_sitemap_config(
    source: &ContentSourceConfigRaw,
) -> Option<&systemprompt_models::SitemapConfig> {
    if !source.enabled {
        return None;
    }
    source.sitemap.as_ref().filter(|cfg| cfg.enabled)
}

fn build_parent_urls(
    sitemap_config: &systemprompt_models::SitemapConfig,
    web_config: &WebConfig,
    base_url: &str,
) -> Vec<SitemapUrl> {
    let Some(parent_config) = sitemap_config.parent_route.as_ref() else {
        return Vec::new();
    };

    if !parent_config.enabled {
        return Vec::new();
    }

    let lastmod = Utc::now().format("%Y-%m-%d").to_string();
    let i18n = &web_config.i18n;

    i18n.supported_locales
        .iter()
        .map(|locale| {
            let prefix = i18n.locale_prefix(locale);
            let alternates = i18n
                .supported_locales
                .iter()
                .map(|alt| SitemapUrlAlternate {
                    hreflang: alt.to_string(),
                    href: format!(
                        "{}{}{}",
                        base_url,
                        i18n.locale_prefix(alt),
                        parent_config.url
                    ),
                })
                .chain(std::iter::once(SitemapUrlAlternate {
                    hreflang: "x-default".to_owned(),
                    href: format!("{}{}", base_url, parent_config.url),
                }))
                .collect();
            SitemapUrl {
                loc: format!("{}{}{}", base_url, prefix, parent_config.url),
                lastmod: lastmod.clone(),
                changefreq: parent_config.changefreq.clone(),
                priority: parent_config.priority,
                alternates,
            }
        })
        .collect()
}

async fn write_sitemap_files(
    web_dir: &Path,
    all_urls: &[SitemapUrl],
    base_url: &str,
) -> Result<()> {
    let sitemap_chunks: Vec<Vec<_>> = all_urls
        .chunks(MAX_URLS_PER_SITEMAP)
        .map(<[_]>::to_vec)
        .collect();

    match sitemap_chunks.as_slice() {
        [] => write_single_sitemap(web_dir, &[]).await,
        [single] => write_single_sitemap(web_dir, single).await,
        _ => write_multiple_sitemaps(web_dir, &sitemap_chunks, base_url).await,
    }
}

async fn write_single_sitemap(web_dir: &Path, urls: &[SitemapUrl]) -> Result<()> {
    let sitemap_xml = build_sitemap_xml(urls);
    let path = web_dir.join("sitemap.xml");
    crate::atomic::write_atomic(&path, sitemap_xml.as_bytes()).await?;

    tracing::debug!(url_count = urls.len(), "Generated sitemap.xml");
    Ok(())
}

async fn write_multiple_sitemaps(
    web_dir: &Path,
    chunks: &[Vec<SitemapUrl>],
    base_url: &str,
) -> Result<()> {
    let sitemap_dir = web_dir.join("sitemaps");
    fs::create_dir_all(&sitemap_dir).await?;

    for (idx, chunk) in chunks.iter().enumerate() {
        write_numbered_sitemap(&sitemap_dir, idx, chunk).await?;
    }

    write_sitemap_index(web_dir, chunks, base_url).await
}

async fn write_numbered_sitemap(sitemap_dir: &Path, idx: usize, urls: &[SitemapUrl]) -> Result<()> {
    let filename = format!("sitemap-{}.xml", idx + 1);
    let sitemap_xml = build_sitemap_xml(urls);
    let path = sitemap_dir.join(&filename);
    crate::atomic::write_atomic(&path, sitemap_xml.as_bytes()).await?;
    tracing::debug!(filename = %filename, url_count = urls.len(), "Generated sitemap file");
    Ok(())
}

async fn write_sitemap_index(
    web_dir: &Path,
    chunks: &[Vec<SitemapUrl>],
    base_url: &str,
) -> Result<()> {
    let index_xml = build_sitemap_index(chunks, base_url);
    let path = web_dir.join("sitemap.xml");
    crate::atomic::write_atomic(&path, index_xml.as_bytes()).await?;
    tracing::debug!(file_count = chunks.len(), "Generated sitemap index");
    Ok(())
}
