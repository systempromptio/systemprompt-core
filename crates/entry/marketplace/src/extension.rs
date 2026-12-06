//! [`MarketplaceHttpExtension`] (`marketplace-http`): the marketplace route
//! set and the marketplace commands.
//!
//! With `http` it contributes one route set at `/api/v1/marketplace` in the
//! content-and-misc role group, behind the public gate with a public request
//! context, under the `marketplace` rate-limit scope with the content budget
//! and the default body limit. Its shape equals the reference composition's
//! conferral for `marketplace-http` at that base. The handlers read the
//! managed repository and the catalogue cache the `managed_resources` member
//! provides, which this member `requires`, and the
//! [`MarketplaceHttpSettings`](crate::http::MarketplaceHttpSettings) its own
//! provide fn builds from the configuration and the system admin.
//!
//! It also contributes the two managed consumer route sets at
//! `/api/v1/consumer` and `/api/v1/consumer-devices` in the managed role
//! group ([`crate::http::managed`]), handler-verified by the managed device
//! credential under the shared consumer evidence rate scope and the 1 MiB body
//! limit, with the kernel's consumer origin guard and the managed consumer
//! response contract. Their state reads the consumer catalogue `gateway-http`
//! provides on the sealed `consumer-catalog` row conferred on this member;
//! without it, or in a server built without the `bridge` feature, they are not
//! mounted (404), and with `marketplace-http` disabled they are not mounted
//! either.
//!
//! With `cli` it contributes the `core marketplace`, `core plugins` and
//! `core skills` groups under the kernel's `core` group, each requesting
//! `KernelGrant::ServicesTree`, the grant their reserved CLI rows list, and
//! the grant-free `core services validate` leaf under the kernel's `core
//! services` group. The `core skills` commands resolve the owner-bound
//! `Arc<OwnerSkillView>` the `managed_resources` member provides.
//!
//! | profile disables | `/api/v1/marketplace` | CLI |
//! |---|---|---|
//! | `marketplace-http` | 404 (consumer routes too) | `core marketplace`, `core plugins`, `core skills`, `core services validate` refused at dispatch |
//! | `managed_resources` | boot refused (required member) | boot refused (required member) |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

pub const MARKETPLACE_HTTP_EXTENSION: &str = "marketplace-http";

/// The member that contributes the marketplace route set.
#[derive(Debug, Clone, Copy, Default)]
pub struct MarketplaceHttpExtension;

impl Extension for MarketplaceHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: MARKETPLACE_HTTP_EXTENSION,
            name: "Marketplace HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    #[cfg_attr(
        not(any(feature = "http", feature = "cli")),
        expect(
            unused_variables,
            reason = "the member contributes its routes only with the http feature and its commands only with the cli feature"
        )
    )]
    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        #[cfg(feature = "http")]
        routes::contribute(c);
        #[cfg(feature = "cli")]
        commands::contribute(c);
        Ok(())
    }
}

#[cfg(feature = "http")]
mod routes {
    use std::sync::Arc;

    use systemprompt_extension::prelude::*;
    use systemprompt_manifest::Config;
    use systemprompt_manifest::services::SystemAdmin;
    use systemprompt_marketplace::MarketplaceCache;
    use systemprompt_marketplace::managed::ManagedRepository;

    use crate::http::{
        MarketplaceHttpSettings, consumer_device_routes, consumer_routes, public_routes,
    };

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.requires::<Arc<ManagedRepository>>()
            .requires::<Arc<MarketplaceCache>>()
            .provide(
                |r: &Resolved<'_>| -> Result<MarketplaceHttpSettings, ProvideError> {
                    let config = r.get::<Arc<Config>>()?;
                    Ok(MarketplaceHttpSettings::of(
                        &config,
                        &r.get::<SystemAdmin>()?,
                    ))
                },
            )
            .routes(public_routes())
            .routes(consumer_routes())
            .routes(consumer_device_routes());
    }
}

#[cfg(feature = "cli")]
mod commands {
    use std::sync::Arc;

    use systemprompt_extension::cli::{CommandClaim, CommandDecl, KernelGrant, parents};
    use systemprompt_extension::prelude::*;
    use systemprompt_marketplace::managed::OwnerSkillView;

    use crate::cli::{MarketplaceCommands, PluginsCommands, SkillsCommands, ValidateArgs};

    const SERVICES_TREE: &[KernelGrant] = &[KernelGrant::ServicesTree];

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.requires::<Arc<OwnerSkillView>>()
            .command(
                CommandDecl::group_under::<parents::Core, MarketplaceCommands>()
                    .requesting(SERVICES_TREE)
                    .claiming(&[CommandClaim::PreservesData]),
            )
            .command(
                CommandDecl::group_under::<parents::Core, PluginsCommands>()
                    .requesting(SERVICES_TREE),
            )
            .command(CommandDecl::leaf_under::<parents::Services, ValidateArgs>())
            .command(
                CommandDecl::group_under::<parents::Core, SkillsCommands>()
                    .requesting(SERVICES_TREE)
                    .claiming(&[CommandClaim::LocalDatabase, CommandClaim::PreservesData]),
            );
    }
}
