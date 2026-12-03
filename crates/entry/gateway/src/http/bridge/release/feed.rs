//! The per-platform release cache the feed's two endpoints share. Each
//! product's routes hold their own feed, and a release channel is cached
//! apart from the default feed of the same platform.
//!
//! Every bridge in the fleet reads the feed on a timer, so resolution is
//! cached against a shared HTTP client with connect and read timeouts. A miss
//! is single-flight per platform, and a forced refresh is honoured at most
//! once per [`REFRESH_INTERVAL`] per platform, so the number of GitHub calls is
//! bounded by the platform count rather than by fleet size or concurrency. A
//! resolution that fails while a previous answer is still held serves that
//! answer — a GitHub blip must not turn into a failed update check for everyone
//! at once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::{Duration, Instant};

use systemprompt_gateway::surface::views::BridgeReleaseSource;
use systemprompt_manifest::services::BridgeReleasesSpec;
use systemprompt_models::bridge::gateway::ReleaseManifest;

use super::CACHE_TTL;
use super::cache::{Cache, RefreshThrottle};
use super::error::ReleaseError;
use super::github::{asset_digest, resolve_asset};
pub use super::upstream::{ResolvedAsset, ResolvedRelease};
use super::upstream::{cache_key, http_client, known_platform, server_version};

pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy)]
struct Upstream<'a> {
    spec: &'a BridgeReleasesSpec,
    secrets: &'a BridgeReleaseSource,
}

#[derive(Debug, Clone, Copy)]
struct Slot<'a> {
    platform: &'a str,
    key: &'a str,
}

#[derive(Debug, Clone, Copy)]
struct Lookup {
    started: Instant,
    bypass_cache: bool,
}

impl Lookup {
    fn since(self) -> Option<Instant> {
        self.bypass_cache.then_some(self.started)
    }
}

/// Router-scoped state for one product's release feed: one HTTP client and
/// the per-platform resolution caches both endpoints read.
///
/// The feed only offers releases this server supports: the newest release
/// whose major.minor is no higher than the server's own version, so a build
/// published ahead of a deployment is not handed to its clients.
#[derive(Debug)]
pub struct ReleaseFeed {
    http: reqwest::Client,
    assets: Cache<ResolvedAsset>,
    digests: Cache<String>,
    refresh: RefreshThrottle,
    ttl: Option<Duration>,
    ceiling: semver::Version,
}

/// One read of a release channel: the channel (`None` is the default) and
/// whether a refresh was asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChannelRead<'a> {
    pub channel: Option<&'a str>,
    pub refresh: bool,
}

impl<'a> ChannelRead<'a> {
    pub const fn cached(channel: Option<&'a str>) -> Self {
        Self {
            channel,
            refresh: false,
        }
    }

    pub const fn fresh(channel: Option<&'a str>) -> Self {
        Self {
            channel,
            refresh: true,
        }
    }
}

impl ReleaseFeed {
    pub fn new() -> Result<Self, ReleaseError> {
        Self::with_ceiling(server_version())
    }

    pub fn with_ceiling(ceiling: semver::Version) -> Result<Self, ReleaseError> {
        Ok(Self {
            http: http_client()?,
            assets: Cache::default(),
            digests: Cache::default(),
            refresh: RefreshThrottle::new(REFRESH_INTERVAL),
            ttl: None,
            ceiling,
        })
    }

    pub fn with_ttl(ttl: Duration) -> Result<Self, ReleaseError> {
        Ok(Self {
            ttl: Some(ttl),
            ..Self::new()?
        })
    }

    #[must_use]
    pub const fn ceiling(&self) -> &semver::Version {
        &self.ceiling
    }

    pub async fn resolve(
        &self,
        spec: &BridgeReleasesSpec,
        secrets: &BridgeReleaseSource,
        platform: &str,
    ) -> Result<ResolvedRelease, ReleaseError> {
        self.resolve_channel(spec, secrets, platform, ChannelRead::cached(None))
            .await
    }

    pub async fn resolve_fresh(
        &self,
        spec: &BridgeReleasesSpec,
        secrets: &BridgeReleaseSource,
        platform: &str,
    ) -> Result<ResolvedRelease, ReleaseError> {
        self.resolve_channel(spec, secrets, platform, ChannelRead::fresh(None))
            .await
    }

    pub async fn resolve_channel(
        &self,
        spec: &BridgeReleasesSpec,
        secrets: &BridgeReleaseSource,
        platform: &str,
        read: ChannelRead<'_>,
    ) -> Result<ResolvedRelease, ReleaseError> {
        let ChannelRead { channel, refresh } = read;
        known_platform(spec, platform)?;
        let key = cache_key(platform, channel);
        let slot = Slot {
            platform,
            key: &key,
        };
        let lookup = Lookup {
            started: Instant::now(),
            bypass_cache: refresh && self.refresh.admit(&key).await,
        };
        let upstream = Upstream { spec, secrets };
        let asset = self.resolve_asset_with(upstream, slot, lookup).await?;
        let sha256 = self.resolve_digest(upstream, slot, &asset, lookup).await?;
        Ok(ResolvedRelease {
            manifest: ReleaseManifest {
                version: asset.version.clone(),
                sha256,
                size: asset.size,
                notes_url: asset.notes_url.clone(),
                notes: asset.notes.clone(),
                rollout: asset.rollout.clone(),
            },
            asset,
        })
    }

    pub async fn resolve_asset(
        &self,
        spec: &BridgeReleasesSpec,
        secrets: &BridgeReleaseSource,
        platform: &str,
    ) -> Result<ResolvedAsset, ReleaseError> {
        self.resolve_channel_asset(spec, secrets, platform, None)
            .await
    }

    pub async fn resolve_channel_asset(
        &self,
        spec: &BridgeReleasesSpec,
        secrets: &BridgeReleaseSource,
        platform: &str,
        channel: Option<&str>,
    ) -> Result<ResolvedAsset, ReleaseError> {
        known_platform(spec, platform)?;
        let key = cache_key(platform, channel);
        let lookup = Lookup {
            started: Instant::now(),
            bypass_cache: false,
        };
        self.resolve_asset_with(
            Upstream { spec, secrets },
            Slot {
                platform,
                key: &key,
            },
            lookup,
        )
        .await
    }

    async fn resolve_asset_with(
        &self,
        upstream: Upstream<'_>,
        slot: Slot<'_>,
        lookup: Lookup,
    ) -> Result<ResolvedAsset, ReleaseError> {
        let Upstream { spec, secrets } = upstream;
        let Slot { platform, key } = slot;
        if !lookup.bypass_cache
            && let Some(fresh) = self.assets.fresh(key, self.ttl()).await
        {
            return Ok(fresh);
        }
        let _flight = self.assets.flight(key).await;
        if let Some(fresh) = self
            .assets
            .fresh_since(key, self.ttl(), lookup.since())
            .await
        {
            return Ok(fresh);
        }
        match resolve_asset(&self.http, spec, secrets, &self.ceiling, platform).await {
            Ok(asset) => {
                self.assets.store(key, asset.clone()).await;
                Ok(asset)
            },
            Err(err) => match self.assets.stale(key).await {
                Some(stale) => {
                    tracing::warn!(
                        platform,
                        feed = key,
                        error = %err,
                        version = %stale.version,
                        "release resolution failed; serving the last known release"
                    );
                    Ok(stale)
                },
                None => Err(err),
            },
        }
    }

    async fn resolve_digest(
        &self,
        upstream: Upstream<'_>,
        slot: Slot<'_>,
        asset: &ResolvedAsset,
        lookup: Lookup,
    ) -> Result<String, ReleaseError> {
        let Upstream { spec, secrets } = upstream;
        let Slot { platform, key } = slot;
        if !lookup.bypass_cache
            && let Some(fresh) = self.digests.fresh(key, self.ttl()).await
        {
            return Ok(fresh);
        }
        let _flight = self.digests.flight(key).await;
        if let Some(fresh) = self
            .digests
            .fresh_since(key, self.ttl(), lookup.since())
            .await
        {
            return Ok(fresh);
        }
        let published = asset
            .sums_url
            .as_deref()
            .ok_or_else(|| ReleaseError::NoChecksums {
                version: asset.version.clone(),
            });
        let fetched = match published {
            Ok(url) => asset_digest(&self.http, spec, secrets, url, &asset.name).await,
            Err(e) => Err(e),
        };
        match fetched {
            Ok(digest) => {
                self.digests.store(key, digest.clone()).await;
                Ok(digest)
            },
            Err(err) => match self.digests.stale(key).await {
                Some(stale) => {
                    tracing::warn!(
                        platform,
                        feed = key,
                        error = %err,
                        "SHA256SUMS fetch failed; serving the last known digest"
                    );
                    Ok(stale)
                },
                None => Err(err),
            },
        }
    }

    pub(super) const fn http(&self) -> &reqwest::Client {
        &self.http
    }

    fn ttl(&self) -> Duration {
        self.ttl.unwrap_or(CACHE_TTL)
    }
}
