//! A member's `SitemapProvider` from the content slot reaches
//! `generate_sitemap`: every provider's `static_urls` lands in
//! `sitemap.xml`, deduplicated by `loc` (a configured source's URL wins over
//! a provider's, and an earlier member's over a later one's). The sitemap
//! index case is covered by `ext_pipeline_db`, which runs the over-limit
//! build with [`static_url_hooks`].

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_content::{ContentHooks, ContentRepository, ContentSlot, ContentSlotBuilder};
use systemprompt_database::DbPool;
use systemprompt_extension::{Resolved, Slot, SlotEntry};
use systemprompt_generator::generate_sitemap;
use systemprompt_identifiers::{ExtensionId, LocaleCode};
use systemprompt_provider_contracts::{
    Dependencies, PlaceholderMapping, ProviderResult, SitemapAlternate, SitemapContext,
    SitemapProvider, SitemapUrlEntry,
};
use systemprompt_runtime::Kernel;
use systemprompt_test_fixtures::{TestBootstrap, ensure_test_bootstrap, test_db_pool};
use systemprompt_traits::{BackgroundTasks, DatabaseHandle};

static SERIALIZE: Mutex<()> = Mutex::new(());

pub(crate) const STATIC_ABOUT: &str = "/static-urls-about";
pub(crate) const STATIC_PRICING: &str = "/static-urls-pricing";
const PARENT_ROUTE: &str = "/static-urls-blog";

const CONTENT_CONFIG_YAML: &str = r#"content_sources:
  blog:
    path: "/static-urls-blog"
    source_id: "staticurlsblog"
    category_id: "default"
    enabled: true
    sitemap:
      enabled: true
      url_pattern: "/static-urls-blog/{slug}"
      priority: 0.8
      changefreq: "weekly"
      fetch_from: ""
      parent_route:
        enabled: true
        url: "/static-urls-blog"
        priority: 0.9
        changefreq: "daily"
"#;

struct StaticPages {
    id: &'static str,
    pages: &'static [(&'static str, f32)],
    alternates: bool,
}

#[async_trait]
impl SitemapProvider for StaticPages {
    fn provider_id(&self) -> &'static str {
        self.id
    }

    fn static_urls(&self, base_url: &str) -> Vec<SitemapUrlEntry> {
        self.pages
            .iter()
            .map(|(path, priority)| SitemapUrlEntry {
                loc: format!("{base_url}{path}"),
                lastmod: "2026-01-01".to_owned(),
                changefreq: "monthly".to_owned(),
                priority: *priority,
                alternates: if self.alternates {
                    vec![SitemapAlternate {
                        hreflang: LocaleCode::try_new("fr").expect("valid LocaleCode"),
                        href: format!("{base_url}/fr{path}"),
                    }]
                } else {
                    Vec::new()
                },
            })
            .collect()
    }

    async fn resolve_placeholders(
        &self,
        _ctx: &SitemapContext<'_>,
        _content: &serde_json::Value,
        _placeholders: &[PlaceholderMapping],
    ) -> ProviderResult<HashMap<String, String>> {
        Ok(HashMap::new())
    }
}

fn member(provider: StaticPages) -> ContentSlotBuilder {
    let provider: Arc<dyn SitemapProvider> = Arc::new(provider);
    let mut builder = ContentSlotBuilder::default();
    builder.sitemap_provider(move |_: &Resolved<'_>| Ok(Some(Arc::clone(&provider))));
    builder
}

pub(crate) fn static_url_hooks(db: &DbPool) -> ContentHooks {
    let first = member(StaticPages {
        id: "static-urls-first",
        pages: &[(STATIC_ABOUT, 0.7), (PARENT_ROUTE, 0.1)],
        alternates: false,
    });
    let second = member(StaticPages {
        id: "static-urls-second",
        pages: &[(STATIC_ABOUT, 0.2), (STATIC_PRICING, 0.6)],
        alternates: true,
    });
    let handle: Arc<dyn DatabaseHandle> = Arc::<systemprompt_database::Database>::clone(db);
    let kernel = Kernel::new(handle, BackgroundTasks::new(), Dependencies::default());
    ContentSlot::build(
        vec![
            SlotEntry::install(ExtensionId::new("static-urls-first"), first),
            SlotEntry::install(ExtensionId::new("static-urls-second"), second),
        ],
        &kernel.resolved(),
    )
    .expect("the static url hooks build")
}

fn install_config(boot: &TestBootstrap) {
    fs::write(
        boot.services_path.join("web/config.yaml"),
        crate::config_error_db::web_config_yaml_with_templates_path(""),
    )
    .expect("write web config");
    fs::write(
        boot.services_path.join("content/config.yaml"),
        CONTENT_CONFIG_YAML,
    )
    .expect("write content config");
    fs::create_dir_all(boot.app_paths.web().dist()).expect("mkdir dist");
}

fn loc_count(xml: &str, path: &str) -> usize {
    xml.matches(&format!("{path}</loc>")).count()
}

#[tokio::test]
async fn provider_static_urls_land_in_the_sitemap_once_per_loc() {
    let _guard = SERIALIZE.lock().unwrap_or_else(|e| e.into_inner());
    let boot = ensure_test_bootstrap();
    let db = test_db_pool().await;
    install_config(boot);

    let config = systemprompt_manifest::ConfigView::of(boot.boot_config());
    generate_sitemap(
        ContentRepository::new(&db),
        &config,
        &boot.app_paths,
        &static_url_hooks(&db),
    )
    .await
    .expect("generate_sitemap");

    let xml = fs::read_to_string(boot.app_paths.web().dist().join("sitemap.xml"))
        .expect("read sitemap.xml");

    assert_eq!(
        loc_count(&xml, STATIC_ABOUT),
        1,
        "one about entry in:\n{xml}"
    );
    assert_eq!(
        loc_count(&xml, STATIC_PRICING),
        1,
        "pricing entry in:\n{xml}"
    );
    assert_eq!(
        loc_count(&xml, PARENT_ROUTE),
        1,
        "one parent route in:\n{xml}"
    );
    assert!(
        xml.contains("<priority>0.7</priority>"),
        "the first member's about entry wins:\n{xml}"
    );
    assert!(
        !xml.contains("<priority>0.2</priority>"),
        "the later member's duplicate about entry is dropped:\n{xml}"
    );
    assert!(
        !xml.contains("<priority>0.1</priority>"),
        "the configured parent route outranks the provider's duplicate:\n{xml}"
    );
    let alternate = format!(
        "hreflang=\"fr\" href=\"{}/fr{STATIC_PRICING}\"",
        config.api_external_url
    );
    assert!(
        xml.contains(&alternate),
        "a provider's alternates are written:\n{xml}"
    );
}

#[tokio::test]
async fn no_sitemap_provider_leaves_only_configured_urls() {
    let _guard = SERIALIZE.lock().unwrap_or_else(|e| e.into_inner());
    let boot = ensure_test_bootstrap();
    let db = test_db_pool().await;
    install_config(boot);

    generate_sitemap(
        ContentRepository::new(&db),
        &systemprompt_manifest::ConfigView::of(boot.boot_config()),
        &boot.app_paths,
        &ContentHooks::default(),
    )
    .await
    .expect("generate_sitemap");

    let xml = fs::read_to_string(boot.app_paths.web().dist().join("sitemap.xml"))
        .expect("read sitemap.xml");
    assert_eq!(loc_count(&xml, STATIC_ABOUT), 0, "{xml}");
    assert_eq!(loc_count(&xml, PARENT_ROUTE), 1, "{xml}");
}
