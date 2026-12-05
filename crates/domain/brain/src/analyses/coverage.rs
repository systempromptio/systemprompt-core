//! [`CoverageAnalysis`].
//!
//! Recalls that ran and injected nothing are requests the brain could not
//! help. A project where most recalls come back empty gets a fact-actions
//! proposal to add a kind or a capture pathway.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::brain::{AnalysisWindow, BrainAnalysis, BrainAnalysisError};
use systemprompt_models::brain::{
    COVERAGE_ANALYSIS, CoverageAction, CoverageNote, ProposalBody, ProposalDraft,
};

use super::store::{AnalysisRepository, ProjectRecalls};

/// A project is under-covered with at least `min_recalls` recalls of which
/// at least `empty_share` injected nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverageThresholds {
    pub min_recalls: i64,
    pub empty_share: f64,
}

impl Default for CoverageThresholds {
    fn default() -> Self {
        Self {
            min_recalls: 20,
            empty_share: 0.5,
        }
    }
}

#[must_use]
pub fn under_covered(recalls: &ProjectRecalls, thresholds: CoverageThresholds) -> bool {
    if recalls.recalls < thresholds.min_recalls.max(1) {
        return false;
    }
    #[expect(clippy::cast_precision_loss, reason = "counts far below 2^52")]
    let share = recalls.empty as f64 / recalls.recalls as f64;
    share >= thresholds.empty_share
}

#[must_use]
pub fn coverage_drafts(
    projects: &[ProjectRecalls],
    thresholds: CoverageThresholds,
) -> Vec<ProposalDraft> {
    projects
        .iter()
        .filter(|c| under_covered(c, thresholds))
        .map(|c| ProposalDraft {
            summary: format!(
                "{} of {} recalls for {} injected no fact; add a kind or capture pathway",
                c.empty,
                c.recalls,
                c.project.as_deref().unwrap_or("requests without a project")
            ),
            body: ProposalBody::Coverage(CoverageNote {
                project: c.project.clone(),
                recalls: c.recalls,
                empty: c.empty,
                action: CoverageAction::AddKindOrPathway,
            }),
        })
        .collect()
}

/// Drafts coverage-gap notes from recalls that injected nothing.
#[derive(Debug, Clone)]
pub struct CoverageAnalysis {
    store: AnalysisRepository,
    thresholds: CoverageThresholds,
}

impl CoverageAnalysis {
    #[must_use]
    pub const fn new(store: AnalysisRepository, thresholds: CoverageThresholds) -> Self {
        Self { store, thresholds }
    }
}

#[async_trait::async_trait]
impl BrainAnalysis for CoverageAnalysis {
    fn name(&self) -> &'static str {
        COVERAGE_ANALYSIS
    }

    async fn analyse(
        &self,
        window: AnalysisWindow,
    ) -> Result<Vec<ProposalDraft>, BrainAnalysisError> {
        let projects = self.store.project_recalls(window).await?;
        Ok(coverage_drafts(&projects, self.thresholds))
    }
}
