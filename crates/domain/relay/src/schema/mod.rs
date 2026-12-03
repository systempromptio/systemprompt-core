//! The relay tables: each table's declarative DDL and the columns the schema
//! validator requires of it.
//!
//! A fresh database installs these files as the baseline; a later change to
//! an established table is a numbered migration, never an edit here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub type RelaySchemaEntry = (&'static str, &'static str, &'static [&'static str]);

pub const RELAY_SCHEMAS: &[RelaySchemaEntry] = &[
    (
        "relay_devices",
        include_str!("relay_devices.sql"),
        &[
            "id",
            "user_id",
            "kind",
            "peer_id",
            "credential_hash",
            "revoked_at",
        ],
    ),
    (
        "relay_pairings",
        include_str!("relay_pairings.sql"),
        &["id", "user_id", "token_hash", "expires_at", "claimed_at"],
    ),
    (
        "relay_mobile_grants",
        include_str!("relay_mobile_grants.sql"),
        &[
            "id",
            "user_id",
            "request_hash",
            "code_hash",
            "code_challenge",
            "redeemed_at",
        ],
    ),
];
