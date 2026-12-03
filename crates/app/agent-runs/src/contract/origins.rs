//! [`RunOrigins`]: the admitted set of declared run origins, and the
//! [`AdmittedOrigin`] proof a queued run carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;
use std::fmt;

use systemprompt_extension::{MemberScope, Resolved, SlotError, build_factories};
use systemprompt_identifiers::ExtensionId;

use super::SLOT;
use super::decl::RunOriginDecl;
use super::hooks::{HooksFactory, SharedRunHooks};

/// Proof that an origin was admitted: only [`RunOrigins::admit`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedOrigin {
    name: String,
}

impl AdmittedOrigin {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for AdmittedOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

struct DeclaredOrigin {
    scope: MemberScope,
    decl: RunOriginDecl,
    hooks: Option<HooksFactory>,
}

/// One origin as the runner executes it: its declaration and built hooks.
#[derive(Clone)]
pub struct OriginRuntime {
    pub decl: RunOriginDecl,
    pub hooks: Option<SharedRunHooks>,
}

impl fmt::Debug for OriginRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OriginRuntime")
            .field("decl", &self.decl)
            .field("hooks", &self.hooks.is_some())
            .finish()
    }
}

impl OriginRuntime {
    #[must_use]
    pub const fn new(decl: RunOriginDecl) -> Self {
        Self { decl, hooks: None }
    }

    #[must_use]
    pub fn with_hooks(mut self, hooks: SharedRunHooks) -> Self {
        self.hooks = Some(hooks);
        self
    }
}

/// Every admitted member's declared run origins, keyed by name.
#[derive(Default)]
pub struct RunOrigins {
    origins: BTreeMap<String, DeclaredOrigin>,
}

impl fmt::Debug for RunOrigins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOrigins")
            .field("names", &self.names())
            .finish()
    }
}

impl RunOrigins {
    pub fn declared(
        owner: &ExtensionId,
        decls: impl IntoIterator<Item = RunOriginDecl>,
    ) -> Result<Self, SlotError> {
        let mut origins = Self::default();
        for decl in decls {
            origins.insert(MemberScope::install(owner.clone()), decl, None)?;
        }
        Ok(origins)
    }

    pub(super) fn insert(
        &mut self,
        scope: MemberScope,
        decl: RunOriginDecl,
        hooks: Option<HooksFactory>,
    ) -> Result<(), SlotError> {
        if decl.name.trim().is_empty() || decl.max_concurrent == 0 {
            return Err(SlotError::Refused {
                slot: SLOT,
                source: format!(
                    "{}: run origin '{}' needs a name and a concurrency of at least 1",
                    scope.owner(),
                    decl.name
                )
                .into(),
            });
        }
        if self.origins.contains_key(&decl.name) {
            return Err(SlotError::DuplicateId {
                slot: SLOT,
                id: decl.name,
            });
        }
        self.origins
            .insert(decl.name.clone(), DeclaredOrigin { scope, decl, hooks });
        Ok(())
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.origins.contains_key(name)
    }

    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.origins.keys().map(String::as_str).collect()
    }

    #[must_use]
    pub fn owner_of(&self, name: &str) -> Option<&ExtensionId> {
        self.origins.get(name).map(|origin| origin.scope.owner())
    }

    #[must_use]
    pub fn decl(&self, name: &str) -> Option<&RunOriginDecl> {
        self.origins.get(name).map(|origin| &origin.decl)
    }

    #[must_use]
    pub fn admit(&self, name: &str) -> Option<AdmittedOrigin> {
        self.origins.get(name).map(|origin| AdmittedOrigin {
            name: origin.decl.name.clone(),
        })
    }

    pub fn runtimes(&self, r: &Resolved<'_>) -> Result<Vec<OriginRuntime>, SlotError> {
        let mut runtimes = Vec::with_capacity(self.origins.len());
        for origin in self.origins.values() {
            let hooks = match &origin.hooks {
                None => None,
                Some(factory) => {
                    build_factories(SLOT, &origin.scope, std::slice::from_ref(factory), r)?
                        .into_iter()
                        .next()
                },
            };
            runtimes.push(OriginRuntime {
                decl: origin.decl.clone(),
                hooks,
            });
        }
        Ok(runtimes)
    }
}
