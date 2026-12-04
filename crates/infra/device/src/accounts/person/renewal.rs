//! The background renewal of an account's UI-session token.
//!
//! One task per held person session, owned by its slot: dropping the slot (a
//! drop, sign-out, removal, the accounts going away) stops it. It renews at
//! the time `schedule` gives, retries a failed renewal while the token still
//! holds, lets an expired token go (the refresh token stays, so the next
//! request renews it) and ends when the instance refuses the refresh. It holds
//! the accounts weakly, so it never keeps them alive.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Weak};
use std::time::Duration;

use chrono::{DateTime, Utc};
use systemprompt_traits::OwnedTask;
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::client::CredentialError;
use systemprompt_identifiers::AccountId;

use crate::accounts::handle::{Accounts, Inner};
use crate::accounts::person::slot::PersonState;
use crate::accounts::schedule::{renewal_delay, retry_delay};

const RENEWAL_TASK: &str = "person-session-renewal";

#[derive(Debug)]
pub(crate) struct PersonRenewal {
    cancel: CancellationToken,
    task: Option<OwnedTask<()>>,
}

impl PersonRenewal {
    fn is_running(&self) -> bool {
        !self.cancel.is_cancelled()
    }

    pub(crate) fn stop(self) {
        self.cancel.cancel();
        if let Some(task) = self.task {
            task.abort();
        }
    }
}

impl Accounts {
    pub(crate) fn person_renewal(
        &self,
        person: &mut PersonState,
        account: &AccountId,
    ) -> Option<PersonRenewal> {
        let running = person
            .slots
            .get_mut(account)
            .and_then(|slot| slot.renewal.take())
            .filter(PersonRenewal::is_running);
        if running.is_some() {
            return running;
        }
        let cancel = self.inner.shutdown.child_token();
        let work = renewal_loop(Arc::downgrade(&self.inner), account.clone(), cancel.clone());
        let runtime = self
            .inner
            .runtime
            .clone()
            .or_else(|| Handle::try_current().ok());
        let task = runtime.map_or_else(
            || {
                tracing::warn!("no tokio runtime to renew UI-session tokens on");
                None
            },
            |runtime| {
                let _entered = runtime.enter();
                Some(OwnedTask::spawn(RENEWAL_TASK, work))
            },
        );
        Some(PersonRenewal { cancel, task })
    }

    async fn person_renewal_step(
        &self,
        account: &AccountId,
        planned: DateTime<Utc>,
    ) -> Option<Plan> {
        let (minted_at, expires_at) = self.person_expiry(account)?;
        if minted_at != planned {
            return Some(Plan::after(minted_at, expires_at));
        }
        let lock = self.person_lock(account);
        let renewed = {
            let _renewing = lock.lock().await;
            self.renew_person(account).await
        };
        match renewed {
            Ok(held) => Some(Plan::after(held.minted_at, held.expires_at)),
            Err(CredentialError::SignedOut | CredentialError::Refused) => None,
            Err(error) => {
                let Some(wait) = retry_delay(expires_at, Utc::now()) else {
                    tracing::info!(
                        account = %account,
                        error = %error,
                        "UI-session renewal failed and the token expired"
                    );
                    self.clear_person_access(account);
                    return None;
                };
                Some(Plan { planned, wait })
            },
        }
    }
}

struct Plan {
    planned: DateTime<Utc>,
    wait: Duration,
}

impl Plan {
    fn after(minted_at: DateTime<Utc>, expires_at: DateTime<Utc>) -> Self {
        Self {
            planned: minted_at,
            wait: renewal_delay(minted_at, expires_at, Utc::now()),
        }
    }
}

async fn renewal_loop(inner: Weak<Inner>, account: AccountId, cancel: CancellationToken) {
    let first = inner.upgrade().and_then(|inner| {
        Accounts { inner }
            .person_expiry(&account)
            .map(|(minted_at, expires_at)| Plan::after(minted_at, expires_at))
    });
    let mut next = first;
    while let Some(plan) = next.take() {
        tokio::select! {
            () = cancel.cancelled() => break,
            () = tokio::time::sleep(plan.wait) => {},
        }
        let Some(inner) = inner.upgrade() else {
            break;
        };
        next = (Accounts { inner })
            .person_renewal_step(&account, plan.planned)
            .await;
    }
    cancel.cancel();
}
