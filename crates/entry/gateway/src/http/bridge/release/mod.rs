//! The release feed the bridge and the harness update from.
//!
//! `GET /v1/bridge/latest` and `GET /v1/bridge/download/{platform}`, the feed
//! the desktop bridge's self-updater reads, and `GET /v1/harness/latest` and
//! `GET /v1/harness/download/{platform}`, the same feed over the harness's
//! releases ([`ReleaseProduct`]). The harness may name a release channel with
//! `channel=`; a channel `gateway.harness_releases.channels` does not declare
//! answers 404, as does any channel on the bridge feed. A manifest carries
//! the release's notes (its Markdown body, cut to [`NOTES_LIMIT`] bytes).
//!
//! Release assets live in a private repository that the bridge has no
//! credential for, so the gateway resolves the newest `bridge-v*` (or
//! `harness-v*`) release this
//! server supports (major.minor no higher than its own version) and proxies
//! the bytes. Resolution happening here is also what lets an operator
//! pin or stage a rollout without shipping a new client.
//!
//! Every bridge in the fleet reads this feed on a timer, so resolution is
//! cached per platform for [`CACHE_TTL`] against a shared HTTP client with
//! connect and read timeouts; misses are single-flight and a `refresh=true`
//! read is honoured at most once per [`REFRESH_INTERVAL`] per platform and
//! channel. A
//! resolution that fails while a previous answer is still held serves that
//! answer — a GitHub blip must not turn into a failed update check for
//! everyone at once.
//!
//! A platform is a key of the product's `assets`. The bridge's Android app
//! is the `android` key naming the signed APK of the same release; it is
//! served as an Android package and `/latest` carries its checksum. A
//! desktop app the discovery document declares (`bridge_instance.clients.
//! windows`, `macos`, `linux`) is the harness feed's platform: with an
//! `artifact_dir` the one installer in that directory is served from the
//! instance's own disk, whatever channel is asked, else the harness release.
//! An app below its floor holds no credential yet, so a platform the
//! discovery document offers is served to an anonymous caller; every other
//! platform and every channel require the caller's credential, the same
//! gateway credential the bridge and the harness present to the manifest. An
//! anonymous caller cannot force a refresh, and a release that does not resolve
//! answers it one fixed 404: the detailed text names the private repository,
//! the tag prefix and the version window, which only an authenticated caller
//! reads.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use systemprompt_manifest::services::BridgeReleasesSpec;
use systemprompt_models::bridge::gateway::ReleaseManifest;

mod cache;
mod error;
mod feed;
mod github;
mod local;
mod product;
mod upstream;

pub use self::error::ReleaseError;
pub use self::feed::{ChannelRead, REFRESH_INTERVAL, ReleaseFeed, ResolvedAsset, ResolvedRelease};
pub use self::github::parse_sha256sums;
pub use self::product::ReleaseProduct;
pub use self::upstream::{NOTES_LIMIT, asset_content_type, release_notes};

use self::github::github;

use super::BridgeRouteState;
use super::error::authenticate_bridge;

pub const CACHE_TTL: Duration = Duration::from_secs(300);

pub type Reply<T> = Pin<Box<dyn Future<Output = Result<T, ReleaseError>> + Send>>;

#[derive(Debug, Deserialize)]
pub struct LatestQuery {
    pub platform: String,
    #[serde(default)]
    pub refresh: bool,
    #[serde(default)]
    pub channel: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DownloadQuery {
    #[serde(default)]
    pub channel: Option<String>,
}

pub fn latest_handler(
    state: &BridgeRouteState,
    product: ReleaseProduct,
    feed: &Arc<ReleaseFeed>,
) -> impl Fn(HeaderMap, Query<LatestQuery>) -> Reply<Json<ReleaseManifest>> + Clone + Send + Sync + 'static
{
    let state = state.clone();
    let feed = Arc::clone(feed);
    move |headers, query| {
        let state = state.clone();
        let feed = Arc::clone(&feed);
        Box::pin(async move { latest(product, state, feed, headers, query).await })
    }
}

pub fn download_handler(
    state: &BridgeRouteState,
    product: ReleaseProduct,
    feed: &Arc<ReleaseFeed>,
) -> impl Fn(HeaderMap, Path<String>, Query<DownloadQuery>) -> Reply<Response>
+ Clone
+ Send
+ Sync
+ 'static {
    let state = state.clone();
    let feed = Arc::clone(feed);
    move |headers, path, query| {
        let state = state.clone();
        let feed = Arc::clone(&feed);
        Box::pin(async move {
            let route = ReleaseRoute {
                product,
                state,
                feed,
            };
            download(route, headers, path, query).await
        })
    }
}

pub async fn latest(
    product: ReleaseProduct,
    state: BridgeRouteState,
    feed: Arc<ReleaseFeed>,
    headers: HeaderMap,
    Query(query): Query<LatestQuery>,
) -> Result<Json<ReleaseManifest>, ReleaseError> {
    if product == ReleaseProduct::Harness
        && let Some((dir, version)) = local_artifact(&state, &query.platform)
    {
        return Ok(Json(local::read(&dir, &version).await?.manifest));
    }
    let channel = query.channel.as_deref();
    let Admitted { spec, caller } =
        admit(product, &state, &headers, &query.platform, channel).await?;
    let secrets = &*state.releases;
    let fresh = query.refresh && caller == Caller::Authenticated;
    let resolved = feed
        .resolve_channel(
            &spec,
            secrets,
            &query.platform,
            ChannelRead {
                channel,
                refresh: fresh,
            },
        )
        .await;
    Ok(Json(resolved.map_err(|err| caller.told(err))?.manifest))
}

/// One release route: the product it serves, the gateway's state and the feed.
struct ReleaseRoute {
    product: ReleaseProduct,
    state: BridgeRouteState,
    feed: Arc<ReleaseFeed>,
}

async fn download(
    route: ReleaseRoute,
    headers: HeaderMap,
    Path(platform): Path<String>,
    Query(query): Query<DownloadQuery>,
) -> Result<Response, ReleaseError> {
    let ReleaseRoute {
        product,
        state,
        feed,
    } = route;
    if product == ReleaseProduct::Harness
        && let Some((dir, version)) = local_artifact(&state, &platform)
    {
        let artifact = local::read(&dir, &version).await?;
        return Ok(attachment(
            &platform,
            &artifact.name,
            Body::from(artifact.bytes),
        ));
    }
    let channel = query.channel.as_deref();
    let Admitted { spec, caller } = admit(product, &state, &headers, &platform, channel).await?;
    let secrets = &*state.releases;
    let asset = feed
        .resolve_channel_asset(&spec, secrets, &platform, channel)
        .await
        .map_err(|err| caller.told(err))?;

    // Why: GitHub's asset API returns JSON metadata unless Accept is
    // application/octet-stream.
    let upstream = github(feed.http(), &spec, secrets, &asset.url)?
        .header(header::ACCEPT, "application/octet-stream")
        .send()
        .await
        .map_err(|source| ReleaseError::Request {
            stage: "asset fetch",
            source,
        })?;

    if !upstream.status().is_success() {
        return Err(ReleaseError::upstream(
            "asset fetch",
            &upstream,
            spec.token_secret.as_deref(),
        ));
    }

    let body = Body::from_stream(upstream.bytes_stream());
    Ok(attachment(&platform, &asset.name, body))
}

fn attachment(platform: &str, name: &str, body: Body) -> Response {
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                asset_content_type(platform).to_owned(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        body,
    )
        .into_response()
}

fn local_artifact(state: &BridgeRouteState, platform: &str) -> Option<(String, semver::Version)> {
    state
        .host
        .services
        .view()
        .config()
        .gateway_config()
        .and_then(|gateway| gateway.local_app_artifact(platform))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caller {
    Authenticated,
    Anonymous,
}

impl Caller {
    fn told(self, err: ReleaseError) -> ReleaseError {
        match self {
            Self::Authenticated => err,
            Self::Anonymous => err.for_anonymous(),
        }
    }
}

struct Admitted {
    spec: BridgeReleasesSpec,
    caller: Caller,
}

async fn admit(
    product: ReleaseProduct,
    state: &BridgeRouteState,
    headers: &HeaderMap,
    platform: &str,
    channel: Option<&str>,
) -> Result<Admitted, ReleaseError> {
    let services = state.host.services.view().config();
    let caller = if channel.is_none() && product.serves_anonymously(&services, platform) {
        Caller::Anonymous
    } else {
        authenticate_bridge(&state.authenticator, headers).await?;
        Caller::Authenticated
    };
    Ok(Admitted {
        spec: product.spec(&services, channel)?,
        caller,
    })
}
