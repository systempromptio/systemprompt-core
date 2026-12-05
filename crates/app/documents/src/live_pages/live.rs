//! What a live page may reach on this instance: its servers and the
//! operator's policy, shared by the broker and by the declaration check.
//!
//! A declaration is checked the way a call will be: each server is declared
//! and enabled here, the policy allows it and each tool, and the server lists
//! each tool for the person declaring it, so a page never declares a tool its
//! author cannot see. Each declared server is shown by the policy's
//! `display_name`, else its connector's, else its id.
//!
//! A call runs without an approval only as a pinned read
//! ([`LivePages::reads`]) within the policy's `reads_per_minute` for one
//! viewer, document and server ([`LivePages::take_read`]). The count is this
//! node's and resets each minute; a node that cannot read its count runs the
//! call as a write. The warning for a listed read that is not pinned is
//! logged once per server, tool and listed digest on each node.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use systemprompt_identifiers::{DocumentId, McpServerId, McpToolName, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::live_pages::{
    Capabilities, LivePageCode, LivePagesPolicy, ServerName,
};

use super::{ListedTool, LivePageActor, LivePageRefusal, LivePageTools, ServerStanding};

/// One MCP server of this instance as a live page sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePageServer {
    pub enabled: bool,
    pub connector_name: Option<String>,
}

/// The instance's live-page surface: its policy, its servers and this node's
/// count of the calls each viewer made without an approval this minute.
#[derive(Debug, Clone, Default)]
pub struct LivePages {
    policy: LivePagesPolicy,
    servers: BTreeMap<McpServerId, LivePageServer>,
    spent: Arc<Mutex<ReadSpend>>,
    warned: Arc<Mutex<UnpinnedSeen>>,
}

type ReadSpend = HashMap<(UserId, DocumentId, McpServerId), (i64, u32)>;

type UnpinnedSeen = HashSet<(McpServerId, McpToolName, Option<String>)>;

const WARNED_CAP: usize = 1024;

impl LivePages {
    #[must_use]
    pub fn new(
        policy: LivePagesPolicy,
        servers: impl IntoIterator<Item = (McpServerId, LivePageServer)>,
    ) -> Self {
        Self {
            policy,
            servers: servers.into_iter().collect(),
            spent: Arc::default(),
            warned: Arc::default(),
        }
    }

    #[must_use]
    pub fn standing(&self, server: &McpServerId) -> ServerStanding {
        match self.servers.get(server) {
            None => ServerStanding::Unknown,
            Some(entry) if !entry.enabled => ServerStanding::Off,
            Some(_) if !self.policy.allows_server(server) => ServerStanding::Closed,
            Some(_) => ServerStanding::Open,
        }
    }

    #[must_use]
    pub fn allows(&self, server: &McpServerId, tool: &McpToolName) -> bool {
        self.policy.allows(server, tool)
    }

    #[must_use]
    pub fn reads(&self, server: &McpServerId, listed: &ListedTool) -> bool {
        let pinned = self
            .policy
            .lists_read(server, &listed.name, listed.schema.as_deref());
        if !pinned
            && self.policy.names_read(server, &listed.name)
            && self.first_warning(server, listed)
        {
            tracing::warn!(
                %server,
                tool = %listed.name,
                schema = listed.schema.as_deref().unwrap_or("none"),
                "a listed read is not pinned to the schema the server lists; it runs as a write"
            );
        }
        pinned && listed.hint.admits_read()
    }

    fn first_warning(&self, server: &McpServerId, listed: &ListedTool) -> bool {
        let Ok(mut warned) = self.warned.lock() else {
            return true;
        };
        if warned.len() >= WARNED_CAP {
            warned.clear();
        }
        warned.insert((server.clone(), listed.name.clone(), listed.schema.clone()))
    }

    #[must_use]
    pub fn take_read(
        &self,
        viewer: &UserId,
        document: &DocumentId,
        server: &McpServerId,
        now: DateTime<Utc>,
    ) -> bool {
        let limit = self.policy.reads_per_minute(server);
        if limit == 0 {
            return false;
        }
        let minute = now.timestamp().div_euclid(60);
        let Ok(mut spent) = self.spent.lock() else {
            return false;
        };
        spent.retain(|_, (at, _)| *at == minute);
        let key = (viewer.clone(), document.clone(), server.clone());
        let (_, count) = spent.entry(key).or_insert((minute, 0));
        if *count >= limit {
            return false;
        }
        *count += 1;
        true
    }

    #[must_use]
    pub fn names(&self, capabilities: Option<&Capabilities>) -> Vec<ServerName> {
        capabilities
            .map_or(&[][..], Capabilities::servers)
            .iter()
            .map(|declared| {
                let id = &declared.server;
                let connector = self
                    .servers
                    .get(id)
                    .and_then(|entry| entry.connector_name.as_deref());
                let name = self
                    .policy
                    .display_name(id)
                    .or(connector)
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or(id.as_str());
                ServerName {
                    id: id.clone(),
                    name: name.to_owned(),
                }
            })
            .collect()
    }

    pub async fn check_declaration(
        &self,
        capabilities: &Capabilities,
        author: &AuthenticatedUser,
        tools: &dyn LivePageTools,
    ) -> Result<(), LivePageRefusal> {
        let actor = LivePageActor {
            user: author,
            session: None,
        };
        self.check_declaration_as(capabilities, actor, tools).await
    }

    pub async fn check_declaration_as(
        &self,
        capabilities: &Capabilities,
        author: LivePageActor<'_>,
        tools: &dyn LivePageTools,
    ) -> Result<(), LivePageRefusal> {
        let refuse = |why: String| Err(LivePageRefusal::told(LivePageCode::BadRequest, why));
        if let Err(why) = capabilities.check_shape() {
            return refuse(why.to_string());
        }
        for declared in capabilities.servers() {
            let server = &declared.server;
            match self.standing(server) {
                ServerStanding::Unknown => {
                    return refuse(format!("this instance has no MCP server `{server}`"));
                },
                ServerStanding::Off => {
                    return refuse(format!("the MCP server `{server}` is switched off"));
                },
                ServerStanding::Closed => {
                    return refuse(format!(
                        "the live-pages policy does not let a page use `{server}`"
                    ));
                },
                ServerStanding::Open => {},
            }
            if let Some(tool) = declared
                .tools
                .iter()
                .find(|tool| !self.allows(server, tool))
            {
                return refuse(format!(
                    "the live-pages policy does not let a page call `{tool}` on `{server}`"
                ));
            }
            let listed = tools.list_tools_as(author, server).await.map_err(|error| {
                LivePageRefusal::told(
                    LivePageCode::ServerUnavailable,
                    format!(
                        "`{server}` could not be asked for its tools: {}",
                        error.code.as_str()
                    ),
                )
            })?;
            if let Some(tool) = declared
                .tools
                .iter()
                .find(|tool| !listed.iter().any(|listed| &listed.name == *tool))
            {
                return refuse(format!("`{server}` lists no tool `{tool}` for you"));
            }
        }
        Ok(())
    }
}
