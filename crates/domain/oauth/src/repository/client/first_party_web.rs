//! The `first_party_web` mark on a declared client: the operator's own web UI,
//! whose code grant mints a browser session.
//!
//! Only the identity plane writes the mark, after it upserts the declared row,
//! and [`ClientRepository::is_first_party_web`] honours it only on an active
//! row that still carries its declaration stamp. Changing the mark revokes the
//! client's outstanding refresh tokens, so no grant outlives the kind of
//! session it was minted for.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::{PgConnection, Postgres, Transaction};
use systemprompt_identifiers::ClientId;

use super::ClientRepository;
use crate::error::OauthResult as Result;

impl ClientRepository {
    pub async fn set_first_party_web_on(
        tx: &mut Transaction<'_, Postgres>,
        client_id: &ClientId,
        first_party_web: bool,
    ) -> Result<()> {
        sqlx::query!(
            r#"
            DELETE FROM oauth_refresh_tokens
            WHERE client_id = $1
              AND EXISTS (SELECT 1 FROM oauth_clients
                          WHERE client_id = $1 AND first_party_web <> $2)
            "#,
            client_id as _,
            first_party_web,
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query!(
            r#"
            UPDATE oauth_clients
            SET first_party_web = $2
            WHERE client_id = $1 AND declared_source IS NOT NULL
            "#,
            client_id as _,
            first_party_web,
        )
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    pub async fn list_first_party_web_on(conn: &mut PgConnection) -> Result<Vec<ClientId>> {
        let ids = sqlx::query_scalar!(
            r#"
            SELECT client_id FROM oauth_clients
            WHERE declared_source IS NOT NULL AND first_party_web
            ORDER BY client_id
            "#
        )
        .fetch_all(conn)
        .await?;
        Ok(ids.into_iter().map(ClientId::new).collect())
    }

    pub async fn is_first_party_web(&self, client_id: &ClientId) -> Result<bool> {
        let first_party_web = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM oauth_clients
                WHERE client_id = $1 AND is_active AND first_party_web
                  AND declared_source IS NOT NULL
            ) AS "first_party_web!"
            "#,
            client_id as _
        )
        .fetch_one(&*self.write_pool)
        .await?;
        Ok(first_party_web)
    }
}
