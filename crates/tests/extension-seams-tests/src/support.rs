use std::sync::Arc;

use async_trait::async_trait;
use systemprompt::device::client::{CredentialError, CredentialSource, Freshness, HttpClient};
use systemprompt::device::protocol::Jwt;
use systemprompt_identifiers::HostId;

pub(crate) const FIXTURE_HOST: &str = "fixture-host";

pub(crate) fn host() -> HostId {
    HostId::try_new(FIXTURE_HOST).expect("fixture host id")
}

pub(crate) fn http() -> HttpClient {
    HttpClient::new("extension-seams-tests/0", host()).expect("http client")
}

#[derive(Debug)]
pub(crate) struct StaticJwt;

#[async_trait]
impl CredentialSource for StaticJwt {
    async fn jwt(&self, _freshness: Freshness) -> Result<Jwt, CredentialError> {
        Ok(Jwt::new("header.claims.signature").expect("jwt"))
    }

    async fn rejected(&self) {}
}

pub(crate) fn credentials() -> Arc<dyn CredentialSource> {
    Arc::new(StaticJwt)
}
