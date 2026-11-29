//! Vetting a repository URL before anything is cloned: https only, no user
//! information, query or fragment, and every address its host resolves to a
//! public one; the first is the address the clone is pinned to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::net::IpAddr;

use systemprompt_models::net::is_blocked_ip;

use super::super::error::RemoteStartError;
use super::HTTPS;

/// A repository URL that passed every check, with the address it is cloned
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VettedRepository {
    pub url: String,
    pub host: String,
    pub port: u16,
    pub address: IpAddr,
}

impl VettedRepository {
    pub(super) fn resolve_pin(&self) -> String {
        match self.address {
            IpAddr::V4(v4) => format!("http.curloptResolve={}:{}:{v4}", self.host, self.port),
            IpAddr::V6(v6) => format!("http.curloptResolve={}:{}:[{v6}]", self.host, self.port),
        }
    }
}

pub(super) fn plain_ref(git_ref: &str) -> bool {
    !git_ref.is_empty()
        && !git_ref.starts_with('-')
        && !git_ref.contains("..")
        && git_ref
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

pub(super) fn refused(repository: &str) -> RemoteStartError {
    RemoteStartError::InvalidCheckout {
        repository: repository.to_owned(),
    }
}

pub async fn vet_repository(repository: &str) -> Result<VettedRepository, RemoteStartError> {
    if repository
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(refused(repository));
    }
    let url = url::Url::parse(repository).map_err(|_unparsed| refused(repository))?;
    let plain = url.scheme() == HTTPS
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    let (Some(host), Some(port)) = (url.host(), url.port_or_known_default()) else {
        return Err(refused(repository));
    };
    if !plain {
        return Err(refused(repository));
    }
    let host_name = match host {
        url::Host::Domain(name) => name.to_owned(),
        url::Host::Ipv4(v4) => v4.to_string(),
        url::Host::Ipv6(v6) => v6.to_string(),
    };
    let addresses: Vec<IpAddr> = tokio::net::lookup_host((host_name.as_str(), port))
        .await
        .map_err(|_unresolved| refused(repository))?
        .map(|addr| addr.ip())
        .collect();
    let Some(address) = addresses.first().copied() else {
        return Err(refused(repository));
    };
    if addresses.iter().any(|ip| is_blocked_ip(*ip)) {
        return Err(refused(repository));
    }
    Ok(VettedRepository {
        url: url.to_string(),
        host: host_name,
        port,
        address,
    })
}
