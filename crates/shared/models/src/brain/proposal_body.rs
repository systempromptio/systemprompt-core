//! [`ProposalBody`]: the typed change a proposal carries, one variant per
//! core analysis and one opaque form for an analysis an extension
//! contributes.
//!
//! A body is stored as three columns: the analysis name, the proposal kind
//! and the analysis-specific content. A core analysis name must decode into
//! its own struct and imply its own kind; any other name decodes as
//! [`ProposalBody::Extension`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::DeserializeOwned;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};
use systemprompt_identifiers::{FactKindId, WorkflowId};

use super::proposal::ProposalKind;

pub const BLOAT_ANALYSIS: &str = "bloat";
pub const RELEVANCE_ANALYSIS: &str = "relevance";
pub const COVERAGE_ANALYSIS: &str = "coverage";

/// What a bloat proposal asks for a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BloatAction {
    RetireKind,
    RaiseMateriality,
}

/// A kind holding many live facts recall rarely injects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BloatDiff {
    pub kind: FactKindId,
    pub facts: i64,
    pub injections: i64,
    pub action: BloatAction,
}

/// One importance weight a relevance proposal scales.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightAdjustment {
    pub workflow: Option<WorkflowId>,
    pub kind: FactKindId,
    pub injected: i64,
    pub cited: i64,
    pub cite_rate: f64,
    pub weight_factor: f64,
}

/// Importance weight adjustments by citation rate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelevanceDiff {
    pub target: String,
    pub adjustments: Vec<WeightAdjustment>,
}

/// What a coverage note asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageAction {
    AddKindOrPathway,
}

/// A project whose recalls mostly inject nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageNote {
    pub project: Option<String>,
    pub recalls: i64,
    pub empty: i64,
    pub action: CoverageAction,
}

/// The change a proposal carries.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "StoredBody")]
pub enum ProposalBody {
    Bloat(BloatDiff),
    Relevance(RelevanceDiff),
    Coverage(CoverageNote),
    Extension {
        analysis: String,
        kind: ProposalKind,
        // JSON: an extension-drafted body is opaque to the core.
        note: serde_json::Value,
    },
}

/// A proposal body as its three stored columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredBody {
    pub analysis: String,
    pub kind: ProposalKind,
    // JSON: the body column holds the analysis-specific content.
    pub body: serde_json::Value,
}

/// Why stored proposal columns do not form a [`ProposalBody`].
#[derive(Debug, thiserror::Error)]
pub enum ProposalBodyError {
    #[error("the body of a {analysis} proposal does not decode")]
    Body {
        analysis: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("a {analysis} proposal is never of kind {kind:?}")]
    KindMismatch {
        analysis: String,
        kind: ProposalKind,
    },
}

impl ProposalBody {
    #[must_use]
    pub const fn analysis(&self) -> &str {
        match self {
            Self::Bloat(_) => BLOAT_ANALYSIS,
            Self::Relevance(_) => RELEVANCE_ANALYSIS,
            Self::Coverage(_) => COVERAGE_ANALYSIS,
            Self::Extension { analysis, .. } => analysis.as_str(),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> ProposalKind {
        match self {
            Self::Bloat(_) | Self::Relevance(_) => ProposalKind::ConfigDiff,
            Self::Coverage(_) => ProposalKind::FactActions,
            Self::Extension { kind, .. } => *kind,
        }
    }

    // JSON: the body as stored and sent, whose shape its analysis and kind select.
    pub fn content(&self) -> Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Bloat(diff) => serde_json::to_value(diff),
            Self::Relevance(diff) => serde_json::to_value(diff),
            Self::Coverage(note) => serde_json::to_value(note),
            Self::Extension { note, .. } => Ok(note.clone()),
        }
    }
}

impl TryFrom<StoredBody> for ProposalBody {
    type Error = ProposalBodyError;

    fn try_from(stored: StoredBody) -> Result<Self, Self::Error> {
        let StoredBody {
            analysis,
            kind,
            body,
        } = stored;
        let typed = match analysis.as_str() {
            BLOAT_ANALYSIS => Self::Bloat(decode(&analysis, body)?),
            RELEVANCE_ANALYSIS => Self::Relevance(decode(&analysis, body)?),
            COVERAGE_ANALYSIS => Self::Coverage(decode(&analysis, body)?),
            _ => {
                return Ok(Self::Extension {
                    analysis: analysis.clone(),
                    kind,
                    note: body,
                });
            },
        };
        if typed.kind() != kind {
            return Err(ProposalBodyError::KindMismatch { analysis, kind });
        }
        Ok(typed)
    }
}

fn decode<T: DeserializeOwned>(
    analysis: &str,
    // JSON: the untyped body, decoded into the type its analysis and kind select.
    body: serde_json::Value,
) -> Result<T, ProposalBodyError> {
    serde_json::from_value(body).map_err(|source| ProposalBodyError::Body {
        analysis: analysis.to_owned(),
        source,
    })
}

impl Serialize for ProposalBody {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = serializer.serialize_struct("ProposalBody", 3)?;
        out.serialize_field("analysis", self.analysis())?;
        out.serialize_field("kind", &self.kind())?;
        match self {
            Self::Bloat(diff) => out.serialize_field("body", diff)?,
            Self::Relevance(diff) => out.serialize_field("body", diff)?,
            Self::Coverage(note) => out.serialize_field("body", note)?,
            Self::Extension { note, .. } => out.serialize_field("body", note)?,
        }
        out.end()
    }
}
