use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use systemprompt_files_entry::http::live_pages::live_pages_routes;
use systemprompt_test_fixtures::{AuthedFixture, seed_bridge_credential};

use super::engine::{Fixture, get, sweep};
use super::table::Family;
use crate::common::{browser_page, request_context};
use crate::documents::{create_markdown, fixture, id_of};
use crate::served_set::{ServedDocuments, served_set};

const LIVE_PAGE_BODY_LIMIT: usize = 4 * 1024 * 1024;

const LIVE_PAGES_PREFIX: &str = "/live-pages";

struct LivePagesFixture {
    documents: ServedDocuments,
    owner: AuthedFixture,
    stranger: AuthedFixture,
    id: String,
}

impl LivePagesFixture {
    fn as_user(&self, user: &AuthedFixture) -> Router {
        let caller = request_context(user.user_id.as_str()).with_browser_session();
        browser_page(
            Router::new()
                .nest(
                    LIVE_PAGES_PREFIX,
                    served_set(&self.documents.ctx, live_pages_routes(), caller.clone()),
                )
                .fallback_service(self.documents.documents(caller)),
        )
    }
}

impl Fixture for LivePagesFixture {
    fn owner(&self) -> Router {
        self.as_user(&self.owner)
    }

    fn stranger(&self) -> Router {
        self.as_user(&self.stranger)
    }

    fn resource(&self) -> &str {
        &self.id
    }

    fn owner_view(&self) -> Request<Body> {
        get(&format!("/{}", self.id))
    }

    fn extra_views(&self) -> Vec<Request<Body>> {
        vec![
            get(&format!("{LIVE_PAGES_PREFIX}/{}/manifest", self.id)),
            get(&format!("{LIVE_PAGES_PREFIX}/{}/permissions", self.id)),
        ]
    }

    fn body_limit(&self) -> usize {
        LIVE_PAGE_BODY_LIMIT
    }
}

#[tokio::test]
async fn a_second_user_is_refused_every_live_page_route() -> Result<()> {
    let (pool, _ctx, documents) = fixture().await?;
    let owner = seed_bridge_credential(&pool, "sweep-live-owner").await?;
    let stranger = seed_bridge_credential(&pool, "sweep-live-stranger").await?;
    let id = id_of(&create_markdown(&documents, &owner).await?);
    sweep(
        &LivePagesFixture {
            documents,
            owner,
            stranger,
            id,
        },
        Family::LivePages,
    )
    .await
}
