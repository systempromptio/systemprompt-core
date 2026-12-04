//! The phone scenario set of `documentation/future/mobile/testing/
//! 02-scenarios-and-ui-tests.md` section 1 as data, and its one runner.
//!
//! Each file under `scenarios/` is one scenario: the scripted instance's
//! configuration (a `PhoneScript`), the steps taken through
//! `systemprompt-mobile`'s public surface, the facts expected afterwards and
//! the requests the instance must have received. A scenario the surface
//! cannot express yet names the surface it lacks in `missing` and is
//! reported as not runnable, never skipped in silence. A scenario whose slice
//! this build leaves out is reported as not composed.

mod act;
mod act_features;
mod drive;
mod facts;
mod facts_runs;
mod facts_talk;
mod step;
mod words;

use std::path::{Path, PathBuf};

use serde::Deserialize;
use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_mobile::compiled_features;
use systemprompt_scripted_instance::PhoneScript;

pub(crate) use facts::Fact;
pub(crate) use step::Step;
use words::RouteWord;

/// One scenario file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scenario {
    pub(crate) number: u32,
    pub(crate) title: String,
    pub(crate) slice: Slice,
    pub(crate) screen: String,
    #[serde(default)]
    pub(crate) app_version: Option<String>,
    #[serde(default)]
    pub(crate) instance: PhoneScript,
    #[serde(default)]
    pub(crate) steps: Vec<Step>,
    #[serde(default)]
    pub(crate) expect: Vec<Fact>,
    #[serde(default)]
    pub(crate) requests: Vec<RequestCount>,
    #[serde(default)]
    pub(crate) unasserted: Vec<String>,
    #[serde(default)]
    pub(crate) missing: Option<String>,
}

/// The feature slice a scenario belongs to. `SignIn` and `Composition`
/// are the composition's own and run in every build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Slice {
    SignIn,
    Composition,
    Chat,
    Runs,
    Approvals,
    Inbox,
    Documents,
    Preferences,
}

impl Slice {
    fn feature(self) -> Option<PhoneFeatureId> {
        let name = match self {
            Self::SignIn | Self::Composition => return None,
            Self::Chat => "chat",
            Self::Runs => "runs",
            Self::Approvals => "approvals",
            Self::Inbox => "inbox",
            Self::Documents => "documents",
            Self::Preferences => "preferences",
        };
        Some(PhoneFeatureId::new(name))
    }
}

/// How many requests one route (and method, when named) must have received.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RequestCount {
    pub(crate) route: RouteWord,
    #[serde(default)]
    pub(crate) method: Option<String>,
    pub(crate) count: usize,
}

/// What became of one scenario.
#[derive(Debug)]
pub(crate) enum Verdict {
    Passed,
    NotRunnable { missing: String },
    NotComposed { feature: PhoneFeatureId },
    Failed { reason: String },
}

pub(crate) fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios")
}

/// Every scenario file, by file name, in name order.
pub(crate) fn load_all() -> Result<Vec<(String, Scenario)>, String> {
    let dir = dir();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut names: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
            let scenario: Scenario =
                serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
            Ok((name, scenario))
        })
        .collect()
}

/// Runs one scenario, or says why it does not run in this build.
pub(crate) async fn run(scenario: &Scenario) -> Verdict {
    if let Some(missing) = &scenario.missing {
        return Verdict::NotRunnable {
            missing: missing.clone(),
        };
    }
    if let Some(feature) = scenario.slice.feature()
        && !compiled_features().contains(&feature)
    {
        return Verdict::NotComposed { feature };
    }
    match drive::run(scenario).await {
        Ok(()) => Verdict::Passed,
        Err(reason) => Verdict::Failed { reason },
    }
}
