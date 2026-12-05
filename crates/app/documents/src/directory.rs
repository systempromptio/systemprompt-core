//! The user-backed [`SubjectDirectory`] the document store resolves grant
//! subjects through.
//!
//! A `user` subject names itself when the user is active, a `role` subject
//! names the active users holding the role, and a subject dimension names
//! the members the first resolver of the kernel's shared audience set
//! ([`AudienceResolvers`]) that handles it returns; a dimension no resolver
//! handles names nobody.
//!
//! A person is shown by display name, full name or username and detailed by
//! username; a label holding `@` is never shown, so a name search lists no
//! address. Only an address lookup echoes the address the caller typed.
//!
//! The role catalogue is the built-in `admin` and `user` roles, the roles
//! extensions declare, and every role an active user holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::AudienceResolvers;
use systemprompt_files::documents::{SubjectDirectory, SubjectDirectoryError, SubjectMatch};
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::UserRole;
use systemprompt_models::notifications::AudienceSubject;
use systemprompt_users::{User, UserError, UserRepository};

use super::subjects::{ROLE_SUBJECT_KIND, USER_SUBJECT_KIND};

/// The [`SubjectDirectory`] over the user repository.
#[derive(Debug, Clone)]
pub struct UserSubjectDirectory {
    users: Arc<UserRepository>,
    catalog_roles: Vec<String>,
    audiences: Arc<AudienceResolvers>,
}

impl UserSubjectDirectory {
    #[must_use]
    pub const fn new(
        users: Arc<UserRepository>,
        catalog_roles: Vec<String>,
        audiences: Arc<AudienceResolvers>,
    ) -> Self {
        Self {
            users,
            catalog_roles,
            audiences,
        }
    }

    async fn dimension_members(
        &self,
        kind: &str,
        value: &str,
        limit: usize,
    ) -> Result<Vec<UserId>, SubjectDirectoryError> {
        let subject = AudienceSubject::Dimension {
            kind: kind.to_owned(),
            value: value.to_owned(),
        };
        let Some(resolver) = self
            .audiences
            .resolvers()
            .iter()
            .find(|resolver| resolver.handles(&subject))
        else {
            return Ok(Vec::new());
        };
        resolver
            .members(&subject, limit)
            .await
            .map_err(|error| SubjectDirectoryError(Box::new(error)))
    }
}

fn lookup_failed(error: UserError) -> SubjectDirectoryError {
    SubjectDirectoryError(Box::new(error))
}

const fn is_listed_person(user: &User) -> bool {
    user.is_active() && !user.is_service_account()
}

fn public_label(label: String) -> Option<String> {
    (!label.contains('@')).then_some(label)
}

fn person(user: User, typed_address: Option<&str>) -> SubjectMatch {
    let handle = public_label(user.name);
    let display = user
        .display_name
        .or(user.full_name)
        .and_then(public_label)
        .or_else(|| handle.clone())
        .unwrap_or_else(|| user.id.as_str().to_owned());
    SubjectMatch {
        value: user.id.as_str().to_owned(),
        detail: typed_address.map(str::to_owned).or(handle),
        display,
    }
}

#[async_trait]
impl SubjectDirectory for UserSubjectDirectory {
    async fn roles_of(&self, user: &UserId) -> Result<Option<Vec<String>>, SubjectDirectoryError> {
        let found = self.users.find_by_id(user).await.map_err(lookup_failed)?;
        Ok(found.filter(User::is_active).map(|u| u.roles))
    }

    async fn roles_of_many(
        &self,
        users: &[UserId],
    ) -> Result<Vec<Option<Vec<String>>>, SubjectDirectoryError> {
        let mut found: HashMap<UserId, Vec<String>> = self
            .users
            .find_by_ids(users)
            .await
            .map_err(lookup_failed)?
            .into_iter()
            .filter(User::is_active)
            .map(|u| (u.id, u.roles))
            .collect();
        Ok(users.iter().map(|user| found.remove(user)).collect())
    }

    async fn members(
        &self,
        kind: &str,
        value: &str,
        limit: usize,
    ) -> Result<Vec<UserId>, SubjectDirectoryError> {
        match kind {
            USER_SUBJECT_KIND => {
                let id = UserId::new(value);
                let found = self.users.find_by_id(&id).await.map_err(lookup_failed)?;
                Ok(found
                    .filter(User::is_active)
                    .map(|u| u.id)
                    .into_iter()
                    .collect())
            },
            ROLE_SUBJECT_KIND => self
                .users
                .list_active_ids_with_role(value, i64::try_from(limit).unwrap_or(i64::MAX))
                .await
                .map_err(lookup_failed),
            _ => self.dimension_members(kind, value, limit).await,
        }
    }

    async fn search_users(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SubjectMatch>, SubjectDirectoryError> {
        let typed_address = query.contains('@').then(|| query.trim());
        let users = self
            .users
            .search_active_people(query, i64::try_from(limit).unwrap_or(i64::MAX))
            .await
            .map_err(lookup_failed)?;
        Ok(users
            .into_iter()
            .filter(|user| !user.is_service_account())
            .map(|user| person(user, typed_address))
            .collect())
    }

    async fn find_people(
        &self,
        users: &[UserId],
    ) -> Result<Vec<SubjectMatch>, SubjectDirectoryError> {
        let mut found: HashMap<UserId, User> = self
            .users
            .find_by_ids(users)
            .await
            .map_err(lookup_failed)?
            .into_iter()
            .filter(is_listed_person)
            .map(|user| (user.id.clone(), user))
            .collect();
        Ok(users
            .iter()
            .filter_map(|user| found.remove(user))
            .map(|user| person(user, None))
            .collect())
    }

    async fn is_person(&self, user: &UserId) -> Result<bool, SubjectDirectoryError> {
        let found = self.users.find_by_id(user).await.map_err(lookup_failed)?;
        Ok(found.as_ref().is_some_and(is_listed_person))
    }

    async fn roles(&self) -> Result<Vec<String>, SubjectDirectoryError> {
        let held = self
            .users
            .list_active_roles()
            .await
            .map_err(lookup_failed)?;
        let mut roles: Vec<String> = [UserRole::Admin, UserRole::User]
            .into_iter()
            .map(|role| role.as_str().to_owned())
            .chain(self.catalog_roles.iter().cloned())
            .chain(held)
            .collect();
        roles.sort();
        roles.dedup();
        Ok(roles)
    }
}
