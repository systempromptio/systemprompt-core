//! [`DocumentsExtension`](crate::extension::DocumentsExtension) (`documents`):
//! the document store's member.
//!
//! After governance it builds the store from the resolved state and provides
//! its bound handles sealed (`Arc<DocumentsHandles>`); the host binds them
//! into the `DocumentsHandlesSlot` it seeded, which the files member's seams,
//! the document jobs, the routes, the issues commands and the MCP toolsets
//! read. From the sealed token authority it builds two narrow views (see
//! [`crate::tokens`]):
//! [`DocumentLinkTokens`](crate::tokens::DocumentLinkTokens), conferred on
//! `files-http`, and the `DynDriveTokens` view, conferred on `files-http`
//! for the bridge Drive routes that member builds; the API mounts them under
//! the gateway whatever `gateway-http`'s standing.
//!
//! It declares the live-page tables (`live_page_*`, see
//! [`crate::live_pages::LivePageRepository`]) and purges a person's consents,
//! approvals and cached reads with them; the call audit stays. It provides
//! the host's live-page surface (`Arc<LivePages>`: the operator's
//! `documents/live-pages.yaml` policy over the declared MCP servers)
//! conferred on `files-http` under the `live-pages` row, which the live-page
//! routes read and whose presence the API mount answers their mount condition
//! from.
//!
//! It contributes the `documents` toolset to the MCP host's `ToolsetSlot`,
//! so a hosted server lists it only in a composition that admits this member.
//!
//! With `http` it provides, sealed, the
//! [`DocumentsKernelService`](crate::http::kernel::DocumentsKernelService) the
//! API reaches through the shared `DocumentsKernel` contract (the
//! folder-entity boot step and the discovery block), and contributes the
//! internal link route set at `/api/v1/internal/links`
//! ([`internal_links_routes`](crate::http::internal_links::internal_links_routes)):
//! handler-verified by the MCP hop token, charged per verified subject on the
//! content subject rate, mounted while `files.documents.enabled` is on; it
//! provides, open, the
//! [`DocumentsHttpSettings`](crate::http::DocumentsHttpSettings) that route
//! reads (the external URL, copied from the configuration), so the route
//! state holds no configuration.
//!
//! It also provides, sealed, the user lookup a hosted MCP server's document
//! tools read (`Arc<DocumentsMcpUsers>`), so the child host builds no user
//! repository of its own, and the issuer of the `document-grants` conferral
//! ([`crate::grants_conferral::DocumentGrantsIssuer`]), which lets a member
//! share, revoke and list grants as a named user in process.
//!
//! With `files.documents.enabled` off the store is still built and the
//! bound handles carry no document service.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::prelude::*;
use systemprompt_mcp_host::contract::ToolsetSlot;
use systemprompt_traits::DynDriveTokens;

use crate::provides::{documents_handles, drive_tokens, link_tokens};

const DOCUMENT_LINK_TOKENS_ROW: ConferralName = ConferralName::new("document-link-tokens");
const DRIVE_TOKENS_ROW: ConferralName = ConferralName::new("drive-tokens");
const LIVE_PAGES_ROW: ConferralName = ConferralName::new("live-pages");

const LIVE_PAGE_SCHEMAS: &[(&str, &str, &[&str])] = &[
    (
        "live_page_manifests",
        include_str!("../schema/live_page_manifests.sql"),
        &["document_id", "capabilities", "contract_version"],
    ),
    (
        "live_page_consents",
        include_str!("../schema/live_page_consents.sql"),
        &["user_id", "document_id", "scope", "granted"],
    ),
    (
        "live_page_approvals",
        include_str!("../schema/live_page_approvals.sql"),
        &["id", "user_id", "document_id", "input_hash", "expires_at"],
    ),
    (
        "live_page_call_cache",
        include_str!("../schema/live_page_call_cache.sql"),
        &[
            "user_id",
            "document_id",
            "input_hash",
            "result",
            "expires_at",
        ],
    ),
    (
        "live_page_tool_calls",
        include_str!("../schema/live_page_tool_calls.sql"),
        &["id", "user_id", "document_id", "outcome", "called_at"],
    ),
];

// Why: a person's consents, approvals and cached reads go with them; the
// call audit is append-only and outlives the person it names.
const LIVE_PAGE_PURGES: &[&str] = &[
    "live_page_consents",
    "live_page_approvals",
    "live_page_call_cache",
];

fn contribute_live_pages(c: &mut Contributions<'_>) {
    for (table, sql, columns) in LIVE_PAGE_SCHEMAS {
        c.schema(
            SchemaDefinition::new(*table, *sql)
                .with_required_columns(columns.iter().map(|column| (*column).into()).collect()),
        );
    }
    for &table in LIVE_PAGE_PURGES {
        c.user_purge(UserPurgeTable {
            table,
            column: "user_id",
            predicate: None,
        });
    }
}
use crate::tokens::DocumentLinkTokens;

pub const DOCUMENTS_EXTENSION: &str = "documents";

/// The member that builds the document store and its token views.
#[derive(Debug, Clone, Copy, Default)]
pub struct DocumentsExtension;

impl Extension for DocumentsExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: DOCUMENTS_EXTENSION,
            name: "Documents",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        crate::mcp::contribute_toolset(c.slot::<ToolsetSlot>());
        contribute_live_pages(c);
        c.migrations(extension_migrations!())
            .provide_conferred(LIVE_PAGES_ROW, crate::provides::live_pages);
        c.provide_sealed_after_governance(documents_handles)
            .provide_sealed(crate::provides::mcp_users)
            .provide_sealed(crate::provides::document_grants)
            .provide_conferred(
                DOCUMENT_LINK_TOKENS_ROW,
                |r: &Resolved<'_>| -> Result<Arc<DocumentLinkTokens>, ProvideError> {
                    Ok(link_tokens(r))
                },
            )
            .provide_conferred(
                DRIVE_TOKENS_ROW,
                |r: &Resolved<'_>| -> Result<DynDriveTokens, ProvideError> { Ok(drive_tokens(r)) },
            );
        #[cfg(feature = "http")]
        c.provide_sealed(
            |_r: &Resolved<'_>| -> Result<systemprompt_extension::router::DynDocumentsKernel, ProvideError> {
                Ok(Arc::new(crate::http::kernel::DocumentsKernelService))
            },
        )
        .provide(
            |r: &Resolved<'_>| -> Result<crate::http::DocumentsHttpSettings, ProvideError> {
                let config = r.get::<Arc<systemprompt_manifest::Config>>()?;
                Ok(crate::http::DocumentsHttpSettings::of(&config))
            },
        )
        .routes(crate::http::internal_links::internal_links_routes());
        Ok(())
    }
}
