//! Repository for `federated_identities` — the `{issuer, external_sub} ->
//! users.id` mapping every federated sign-in resolves through.
//!
//! [`UserRepository::resolve_federated`] is the only way an external identity
//! reaches a local account: SSO, token exchange and chat-platform senders all
//! call it. Under one transaction it returns an existing link, links an
//! eligible account by verified email when the issuer's [`LinkPolicy`] allows
//! it, refuses a verified email an existing account owns otherwise, or
//! provisions a fresh account. It is also the one owner of the sign-in status
//! rule: whichever way it resolves, an account that is not active or not an
//! interactive human account is refused. An email link needs the issuer's
//! `email_verified` and a verified email on the target; an email held by a
//! deleted or archived account refuses rather than colliding. A link records
//! whether the issuer provisioned its account, which decides whether the
//! issuer's roles may be written to it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod provision;
mod rekey;

pub use rekey::{IssuerRekeyOutcome, IssuerRekeyPlan};

use sqlx::Acquire;
use systemprompt_identifiers::UserId;
use systemprompt_traits::{FederatedIdentityClaims, FederatedLink, FederatedRefusal, LinkPolicy};

use crate::error::{Result, UserError};
use crate::models::{User, UserRole, UserRow, UserStatus, normalise_email};
use crate::repository::UserRepository;

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

/// One external identity linked to an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedFederatedIdentity {
    pub issuer: String,
    pub external_sub: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub last_seen_at: chrono::DateTime<chrono::Utc>,
}

impl UserRepository {
    pub async fn list_federated_for_user(
        &self,
        user_id: &UserId,
    ) -> Result<Vec<LinkedFederatedIdentity>> {
        let rows = sqlx::query_as!(
            LinkedFederatedIdentity,
            r#"
            SELECT issuer, external_sub, created_at, last_seen_at
            FROM federated_identities
            WHERE user_id = $1
            ORDER BY last_seen_at DESC NULLS LAST, issuer
            "#,
            user_id as _,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn unlink_federated(&self, user_id: &UserId, issuer: &str) -> Result<u64> {
        let result = sqlx::query!(
            "DELETE FROM federated_identities WHERE user_id = $1 AND issuer = $2",
            user_id as _,
            issuer,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }
}

impl UserRepository {
    pub async fn find_federated(&self, issuer: &str, external_sub: &str) -> Result<Option<UserId>> {
        let row = sqlx::query!(
            "SELECT user_id FROM federated_identities WHERE issuer = $1 AND external_sub = $2",
            issuer,
            external_sub
        )
        .fetch_optional(&*self.pool)
        .await?;

        Ok(row.map(|r| UserId::new(r.user_id)))
    }

    pub async fn resolve_federated(
        &self,
        issuer: &str,
        external_sub: &str,
        claims: &FederatedIdentityClaims,
        policy: &LinkPolicy,
    ) -> Result<(User, FederatedLink)> {
        let mut conn = self.write_pool.acquire().await?;
        let mut tx = conn.begin().await?;

        lock_first_touch(&mut tx, &format!("federated:{issuer}\n{external_sub}")).await?;
        let verified_email = verified_email(claims);
        if let Some(email) = verified_email.as_deref() {
            lock_first_touch(&mut tx, &format!("email:{email}")).await?;
        }

        if let Some((user, provisioned)) =
            touch_existing_link(&mut tx, issuer, external_sub).await?
        {
            refuse_unusable(&user)?;
            tx.commit().await?;
            return Ok((user, FederatedLink::Existing { provisioned }));
        }

        if let Some(email) = verified_email.as_deref()
            && let Some(owner) = find_email_owner(&mut tx, email).await?
        {
            if !policy.link_by_email {
                return Err(UserError::FederatedRefused(FederatedRefusal::EmailInUse));
            }
            if !is_linkable(&owner) {
                return Err(UserError::FederatedRefused(
                    FederatedRefusal::TargetIneligible,
                ));
            }
            insert_link(&mut tx, issuer, external_sub, &owner.id, false).await?;
            tx.commit().await?;
            return Ok((owner, FederatedLink::Linked));
        }

        if !policy.auto_provision {
            return Err(UserError::FederatedRefused(
                FederatedRefusal::NotProvisioned,
            ));
        }
        let user = provision::insert_federated_user(&mut tx, issuer, external_sub, claims).await?;
        refuse_unusable(&user)?;
        tx.commit().await?;
        Ok((user, FederatedLink::Provisioned))
    }
}

fn verified_email(claims: &FederatedIdentityClaims) -> Option<String> {
    claims
        .email
        .as_deref()
        .filter(|_| claims.email_verified)
        .map(normalise_email)
}

fn is_usable(user: &User) -> bool {
    user.status == UserStatus::Active && !user.is_service_account() && !user.is_bot
}

fn refuse_unusable(user: &User) -> Result<()> {
    if is_usable(user) {
        Ok(())
    } else {
        Err(UserError::FederatedRefused(
            FederatedRefusal::AccountUnavailable,
        ))
    }
}

fn is_linkable(user: &User) -> bool {
    user.email_verified
        && user.status == UserStatus::Active
        && !user.is_service_account()
        && !user.is_bot
        && user
            .roles
            .iter()
            .all(|role| role == UserRole::User.as_str())
}

async fn lock_first_touch(tx: &mut Tx<'_>, key: &str) -> Result<()> {
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
        .fetch_one(&mut **tx)
        .await?;
    Ok(())
}

async fn insert_link(
    tx: &mut Tx<'_>,
    issuer: &str,
    external_sub: &str,
    user_id: &UserId,
    provisioned: bool,
) -> Result<()> {
    sqlx::query!(
        "INSERT INTO federated_identities (issuer, external_sub, user_id, provisioned) VALUES \
         ($1, $2, $3, $4)",
        issuer,
        external_sub,
        user_id as _,
        provisioned
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn touch_existing_link(
    tx: &mut Tx<'_>,
    issuer: &str,
    external_sub: &str,
) -> Result<Option<(User, bool)>> {
    let Some(existing) = sqlx::query!(
        "UPDATE federated_identities SET last_seen_at = CURRENT_TIMESTAMP WHERE issuer = $1 \
         AND external_sub = $2 RETURNING user_id, provisioned",
        issuer,
        external_sub
    )
    .fetch_optional(&mut **tx)
    .await?
    else {
        return Ok(None);
    };
    let user = sqlx::query_as!(
        UserRow,
        r#"
        SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus",
               email_verified, roles, avatar_url, is_bot, is_scanner,
               created_at, updated_at, account_kind
        FROM users WHERE id = $1
        "#,
        existing.user_id
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(UserError::from)
    .and_then(User::try_from)?;
    Ok(Some((user, existing.provisioned)))
}

async fn find_email_owner(tx: &mut Tx<'_>, email: &str) -> Result<Option<User>> {
    sqlx::query_as!(
        UserRow,
        r#"
        SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus",
               email_verified, roles, avatar_url, is_bot, is_scanner,
               created_at, updated_at, account_kind
        FROM users WHERE email = $1
        "#,
        email
    )
    .fetch_optional(&mut **tx)
    .await?
    .map(User::try_from)
    .transpose()
}
