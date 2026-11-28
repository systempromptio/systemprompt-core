//! The agents a signed-in user may talk to.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_models::{AgentCard, ApiPaths, CollectionResponse};

use crate::phone::{PhoneClient, PhoneResult};

impl PhoneClient {
    /// Every agent the instance's registry lists for the caller.
    pub async fn list_agents(&self) -> PhoneResult<Vec<AgentCard>> {
        let url = self.url(ApiPaths::AGENTS_REGISTRY, &[])?;
        let page: CollectionResponse<AgentCard> = self.call(self.request(Method::GET, url)).await?;
        Ok(page.data)
    }
}
