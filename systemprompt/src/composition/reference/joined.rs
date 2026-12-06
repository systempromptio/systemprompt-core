//! Every privileged shape a core member holds, in one table.
//!
//! The shapes every composition has come first, then the identity, documents,
//! files, gateway, agent, MCP proxy and scheduler routes', the relay's, and the
//! Slack and Teams shapes their features add.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::PrivilegedShape;

use super::messaging_shapes::{slack, teams};
use super::shapes::ALWAYS;
use super::{
    agent_shapes, documents_shapes, files_shapes, gateway_shapes, identity_shapes, mcp_shapes,
    relay_shapes, scheduler_shapes,
};

const SHAPE_COUNT: usize = ALWAYS.len()
    + identity_shapes::SHAPES.len()
    + documents_shapes::SHAPES.len()
    + files_shapes::SHAPES.len()
    + gateway_shapes::SHAPES.len()
    + agent_shapes::SHAPES.len()
    + mcp_shapes::SHAPES.len()
    + scheduler_shapes::SHAPES.len()
    + relay_shapes::SHAPES.len()
    + slack::SHAPES.len()
    + teams::SHAPES.len();

const fn joined() -> [PrivilegedShape; SHAPE_COUNT] {
    let mut out = [ALWAYS[0]; SHAPE_COUNT];
    let mut at = 0;
    let parts: [&[PrivilegedShape]; 11] = [
        &ALWAYS,
        identity_shapes::SHAPES,
        documents_shapes::SHAPES,
        files_shapes::SHAPES,
        gateway_shapes::SHAPES,
        agent_shapes::SHAPES,
        mcp_shapes::SHAPES,
        scheduler_shapes::SHAPES,
        relay_shapes::SHAPES,
        slack::SHAPES,
        teams::SHAPES,
    ];
    let mut part = 0;
    while part < parts.len() {
        let mut i = 0;
        while i < parts[part].len() {
            out[at] = parts[part][i];
            at += 1;
            i += 1;
        }
        part += 1;
    }
    out
}

const JOINED: [PrivilegedShape; SHAPE_COUNT] = joined();

pub(super) const MEMBER_SHAPES: &[PrivilegedShape] = &JOINED;
