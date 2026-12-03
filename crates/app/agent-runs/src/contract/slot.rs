//! [`RunOriginSlot`]: the contribution point a member declares its run
//! origins through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use systemprompt_extension::{Factory, Resolved, Slot, SlotEntry, SlotError, SlotOrder};

use super::decl::RunOriginDecl;
use super::hooks::{HooksFactory, SharedRunHooks};
use super::origins::RunOrigins;

/// The run origin contribution point, owned by the agent-runs capability.
#[derive(Debug, Clone, Copy)]
pub struct RunOriginSlot;

/// One member's declared origins, stored until the slot is built.
#[derive(Default)]
pub struct RunOriginSlotBuilder {
    origins: Vec<(RunOriginDecl, Option<HooksFactory>)>,
}

impl fmt::Debug for RunOriginSlotBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOriginSlotBuilder")
            .field(
                "origins",
                &self
                    .origins
                    .iter()
                    .map(|(decl, _)| &decl.name)
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl RunOriginSlotBuilder {
    pub fn origin(&mut self, decl: RunOriginDecl) -> &mut Self {
        self.origins.push((decl, None));
        self
    }

    pub fn origin_with_hooks<F: Factory<SharedRunHooks>>(
        &mut self,
        decl: RunOriginDecl,
        hooks: F,
    ) -> &mut Self {
        self.origins.push((decl, Some(Box::new(hooks))));
        self
    }
}

impl Slot for RunOriginSlot {
    type Builder = RunOriginSlotBuilder;
    type Built = RunOrigins;
    const ORDER: SlotOrder = SlotOrder::CoreFirst;

    fn build(
        entries: Vec<SlotEntry<Self::Builder>>,
        _r: &Resolved<'_>,
    ) -> Result<Self::Built, SlotError> {
        let mut origins = RunOrigins::default();
        for entry in entries {
            let scope = entry.scope();
            for (decl, hooks) in entry.builder.origins {
                origins.insert(scope.clone(), decl, hooks)?;
            }
        }
        Ok(origins)
    }
}
