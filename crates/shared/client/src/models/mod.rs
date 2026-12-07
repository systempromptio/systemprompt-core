//! Models: the instance's model catalog as `GET /v1/models` lists it to the
//! signed-in caller.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::catalog::ModelCatalog;

use crate::phone::{PhoneClient, PhoneResult};

impl PhoneClient {
    pub async fn list_models(&self) -> PhoneResult<ModelCatalog> {
        let url = self.url(ApiPaths::GATEWAY_MODELS, &[])?;
        self.call(self.request(Method::GET, url)).await
    }
}
