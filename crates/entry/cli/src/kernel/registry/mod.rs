//! The validated command registry the CLI builds its tree from.
//!
//! The registry is built from the composition's [`DeclaredCommands`] and the
//! kernel's own contributed built-ins, before the profile is loaded. Every
//! entry that claims a reserved CLI path of the handoff's
//! [`Reservations`] table, or requests a [`KernelGrant`] or makes a
//! [`CommandClaim`], is re-checked here: the path's listed owner id must own
//! it, every requested grant and every listed claim must be listed for that
//! path, and no owner may hold reserved paths under two owner ids. The
//! owner is bound to its standing as well as its id: a member entry holds a
//! reserved path only when the owner id the composition stamped from the
//! member's core terms is the path's owner, so a handoff naming an owner id
//! without that standing is refused. A
//! command attaches under a kernel group or under another entry, and never
//! shadows an existing subcommand; a kernel command declared under a member's
//! group is registered only when that group is declared, and every entry is
//! attached after the entry it attaches under.
//!
//! Resolution returns the parsed command with its owner, so the runner can
//! refuse a command whose owner the profile disables before it runs. It
//! refuses a resolved descriptor holding a grant, or making a claim, its
//! declaration does not list, and projects the command's `--database-url`
//! routing from the declaration's claims.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use clap::{ArgMatches, Command};
use systemprompt_extension::cli::{
    CommandClaim, CommandDecl, GrantedPlane, KernelGrant, ParsedCommand, REGISTERED_DISPLAY_ORDER,
};
use systemprompt_extension::reserved::{KERNEL_OWNER, Reservations};
use systemprompt_extension::{DeclaredCommands, StandingTag};
use systemprompt_identifiers::ExtensionId;

use super::registry_error::{RegistryError, ResolveError};

use self::checks::{attaches_under_kernel_or, recheck_reserved, refuse_duplicates};

mod checks;

/// Who contributed a registry entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CommandOwner {
    Kernel,
    Member(ExtensionId),
}

impl std::fmt::Display for CommandOwner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kernel => f.write_str(KERNEL_OWNER),
            Self::Member(id) => f.write_str(id.as_str()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RegistryEntry {
    owner: CommandOwner,
    core: Option<&'static str>,
    decl: CommandDecl,
}

impl RegistryEntry {
    #[must_use]
    pub const fn owner(&self) -> &CommandOwner {
        &self.owner
    }

    #[must_use]
    pub const fn decl(&self) -> &CommandDecl {
        &self.decl
    }

    fn holds(&self, owner: &str) -> bool {
        match &self.owner {
            CommandOwner::Kernel => owner == KERNEL_OWNER,
            CommandOwner::Member(id) => {
                owner != KERNEL_OWNER && id.as_str() == owner && self.core == Some(owner)
            },
        }
    }

    fn path_text(&self) -> String {
        self.decl.path().join(" ")
    }

    fn is_at(&self, path: &[&str]) -> bool {
        path.split_last()
            .is_some_and(|(name, parent)| *name == self.decl.name() && parent == self.decl.parent())
    }
}

#[must_use]
pub fn kernel_commands() -> Vec<CommandDecl> {
    vec![CommandDecl::group::<crate::commands::build::BuildCommands>()]
}

/// A command line resolved to a registry entry: its owner, its path and the
/// parsed command.
#[derive(Debug, Clone)]
pub struct ResolvedCommand {
    pub owner: CommandOwner,
    pub core: Option<&'static str>,
    pub identity_plane: bool,
    pub path: Vec<&'static str>,
    pub parsed: ParsedCommand,
}

impl ResolvedCommand {
    #[must_use]
    pub fn member_scope(&self) -> Option<(&ExtensionId, StandingTag)> {
        let CommandOwner::Member(id) = &self.owner else {
            return None;
        };
        let core = self
            .core
            .is_some_and(|core| core != KERNEL_OWNER && core == id.as_str());
        Some((
            id,
            if core {
                StandingTag::Core
            } else {
                StandingTag::Install
            },
        ))
    }
}

/// The validated set of contributed commands.
#[derive(Debug, Clone)]
pub struct CommandRegistry {
    entries: Vec<RegistryEntry>,
    reservations: Reservations,
}

impl CommandRegistry {
    pub fn build(
        declared: &DeclaredCommands,
        kernel: &[CommandDecl],
    ) -> Result<Self, RegistryError> {
        let mut entries: Vec<RegistryEntry> = kernel
            .iter()
            .filter(|decl| attaches_under_kernel_or(declared, decl))
            .map(|decl| RegistryEntry {
                owner: CommandOwner::Kernel,
                core: Some(KERNEL_OWNER),
                decl: *decl,
            })
            .collect();
        entries.extend(declared.commands().iter().map(|command| RegistryEntry {
            owner: CommandOwner::Member(command.owner.clone()),
            core: command.core,
            decl: command.decl,
        }));
        let reservations = declared.reservations().checked()?;
        refuse_duplicates(&entries)?;
        recheck_reserved(reservations, &entries)?;
        Ok(Self {
            entries,
            reservations,
        })
    }

    pub fn entries(&self) -> &[RegistryEntry] {
        &self.entries
    }

    pub fn assemble(&self, mut root: Command) -> Result<Command, RegistryError> {
        let mut unslotted = 0;
        let mut ordered: Vec<&RegistryEntry> = self.entries.iter().collect();
        ordered.sort_by_key(|entry| entry.decl.parent().len());
        for entry in ordered {
            let parent = self
                .entries
                .iter()
                .find(|other| other.is_at(entry.decl.parent()));
            let mut command = entry.decl.command();
            if entry.decl.parent().is_empty()
                && command.get_display_order() == REGISTERED_DISPLAY_ORDER
            {
                command = command.display_order(REGISTERED_DISPLAY_ORDER + unslotted);
                unslotted += 1;
            }
            root = attach(root, entry.decl.parent(), command, entry, parent)?;
        }
        Ok(root)
    }

    pub fn resolve(&self, matches: &ArgMatches) -> Result<Option<ResolvedCommand>, ResolveError> {
        let mut path: Vec<&str> = Vec::new();
        let mut current = matches;
        let mut deepest = None;
        while let Some((name, sub)) = current.subcommand() {
            path.push(name);
            if let Some(entry) = self.entries.iter().find(|entry| entry.is_at(&path)) {
                deepest = Some((entry, sub));
            }
            current = sub;
        }
        let Some((entry, sub)) = deepest else {
            return Ok(None);
        };
        let parsed = entry.decl.resolve(sub)?;
        let descriptor = parsed.descriptor();
        if let Some(grant) = KernelGrant::ALL
            .into_iter()
            .find(|grant| descriptor.holds(*grant) && !entry.decl.grants().contains(grant))
        {
            return Err(RegistryError::UndeclaredGrant {
                path: entry.path_text(),
                owner: entry.owner.clone(),
                grant,
            }
            .into());
        }
        if let Some(claim) = CommandClaim::ALL
            .into_iter()
            .find(|claim| descriptor.makes(*claim) && !entry.decl.claims().contains(claim))
        {
            return Err(RegistryError::UndeclaredClaim {
                path: entry.path_text(),
                owner: entry.owner.clone(),
                claim,
            }
            .into());
        }
        let identity_plane = entry.core.is_some_and(|core| {
            core != KERNEL_OWNER
                && matches!(&entry.owner, CommandOwner::Member(id) if id.as_str() == core)
                && self
                    .reservations
                    .cli_grants(core, KernelGrant::ConfigPlaneWriter(GrantedPlane::Identity))
        });
        Ok(Some(ResolvedCommand {
            owner: entry.owner.clone(),
            core: entry.core,
            identity_plane,
            path: entry.decl.path(),
            parsed: parsed.granted(entry.decl.grants(), entry.decl.claims()),
        }))
    }
}

fn attach(
    mut parent: Command,
    rest: &[&str],
    child: Command,
    entry: &RegistryEntry,
    registered_parent: Option<&RegistryEntry>,
) -> Result<Command, RegistryError> {
    let Some((head, tail)) = rest.split_first() else {
        if parent.find_subcommand(child.get_name()).is_some() {
            return Err(registered_parent.map_or_else(
                || RegistryError::ShadowsKernel {
                    path: entry.path_text(),
                    claimant: entry.owner.clone(),
                },
                |owner| RegistryError::ShadowsGroup {
                    path: entry.path_text(),
                    claimant: entry.owner.clone(),
                    parent: owner.owner.clone(),
                },
            ));
        }
        return Ok(parent.subcommand(child));
    };
    let Some(existing) = parent
        .get_subcommands_mut()
        .find(|sub| sub.get_name() == *head)
    else {
        return Err(RegistryError::UnknownParent {
            path: entry.path_text(),
            claimant: entry.owner.clone(),
        });
    };
    *existing = attach(
        std::mem::take(existing),
        tail,
        child,
        entry,
        registered_parent,
    )?;
    Ok(parent)
}
