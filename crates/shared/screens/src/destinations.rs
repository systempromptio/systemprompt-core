//! The extension destinations a signed-in harness offers (Drive, Brain and
//! Governance) and whether the instance admits each one.
//!
//! A destination the instance admits is drawn as usual. One it states it
//! does not admit is drawn disabled, with one line the surface words from
//! the [`NotAdmittedReason`]. One it says nothing about (an instance older
//! than the statement) is drawn as it always was.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// An extension destination of the harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExtensionDestination {
    Drive,
    Brain,
    Governance,
}

impl ExtensionDestination {
    /// Every destination, in the order the surface lists them.
    pub const ALL: [Self; 3] = [Self::Drive, Self::Brain, Self::Governance];

    /// The extension id the instance names this destination by.
    #[must_use]
    pub const fn extension_id(self) -> &'static str {
        match self {
            Self::Drive => "drive",
            Self::Brain => "brain",
            Self::Governance => "governance",
        }
    }
}

/// Why the instance does not admit a destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotAdmittedReason {
    /// The instance serves no harness host at all.
    HarnessWithheld,
    /// The instance serves the harness but does not admit this extension.
    ExtensionNotAdmitted,
}

/// One destination as the instance states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DestinationAdmission {
    Admitted,
    NotAdmitted(NotAdmittedReason),
    Unstated,
}

impl DestinationAdmission {
    /// Whether the surface lets the person open the destination: an
    /// unstated one opens as it did before the instance could say.
    #[must_use]
    pub const fn opens(self) -> bool {
        !matches!(self, Self::NotAdmitted(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DestinationEntry {
    pub destination: ExtensionDestination,
    pub admission: DestinationAdmission,
}

/// The destinations the title bar and sidebar list, each with its admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationsModel {
    pub entries: Vec<DestinationEntry>,
}

impl DestinationsModel {
    /// Every destination unstated: what a surface shows before any instance
    /// has said anything.
    #[must_use]
    pub fn unstated() -> Self {
        Self::from_fn(|_| DestinationAdmission::Unstated)
    }

    #[must_use]
    pub fn from_fn(admission: impl Fn(ExtensionDestination) -> DestinationAdmission) -> Self {
        Self {
            entries: ExtensionDestination::ALL
                .into_iter()
                .map(|destination| DestinationEntry {
                    destination,
                    admission: admission(destination),
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn admission(&self, destination: ExtensionDestination) -> DestinationAdmission {
        self.entries
            .iter()
            .find(|entry| entry.destination == destination)
            .map_or(DestinationAdmission::Unstated, |entry| entry.admission)
    }
}
