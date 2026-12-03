//! Whether an install receives the release the feed offers it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::bridge::rollout::ReleaseRollout;

use super::cohort::RolloutBucket;
use crate::error::UpdateError;
use crate::status::parse_local;

/// What the install knows when it weighs an offered release.
#[derive(Debug, Clone, Copy)]
pub struct RolloutCheck<'a> {
    pub offered: &'a str,
    pub running: &'a str,
    pub floor: Option<&'a str>,
    pub rollout: Option<&'a ReleaseRollout>,
    pub organization: Option<&'a str>,
    pub bucket: Option<RolloutBucket>,
}

/// Why an install was admitted to, or held back from, an offered release.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum AdmissionReason {
    Forced { floor: String },
    NoRollout,
    OtherVersion { rollout: String },
    Invalid { problem: String },
    NamesNoOne,
    Held,
    Organization { organization: String },
    WithinPercent { percent: u8 },
    HeldBack { percent: u8 },
}

/// The outcome of weighing a release against its rollout.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Admission {
    pub admitted: bool,
    pub required: bool,
    #[serde(flatten)]
    pub reason: AdmissionReason,
}

impl Admission {
    const fn open(reason: AdmissionReason) -> Self {
        Self {
            admitted: true,
            required: false,
            reason,
        }
    }

    const fn closed(reason: AdmissionReason) -> Self {
        Self {
            admitted: false,
            required: false,
            reason,
        }
    }
}

pub fn decide(check: &RolloutCheck<'_>) -> Result<Admission, UpdateError> {
    let offered =
        semver::Version::parse(check.offered).map_err(|source| UpdateError::BadRemoteVersion {
            version: check.offered.to_owned(),
            source,
        })?;
    let running = parse_local(check.running)?;
    if let Some(floor) = check.floor {
        let floor =
            semver::Version::parse(floor).map_err(|source| UpdateError::BadFloorVersion {
                version: floor.to_owned(),
                source,
            })?;
        if running < floor && offered >= floor {
            return Ok(Admission {
                admitted: true,
                required: true,
                reason: AdmissionReason::Forced {
                    floor: floor.to_string(),
                },
            });
        }
    }
    let Some(rollout) = check.rollout else {
        return Ok(Admission::open(AdmissionReason::NoRollout));
    };
    Ok(weigh(rollout, &offered.to_string(), check))
}

fn weigh(rollout: &ReleaseRollout, offered: &str, check: &RolloutCheck<'_>) -> Admission {
    if rollout.version != offered {
        return Admission::open(AdmissionReason::OtherVersion {
            rollout: rollout.version.clone(),
        });
    }
    if let Err(problem) = rollout.check(offered) {
        return Admission::open(AdmissionReason::Invalid {
            problem: problem.to_string(),
        });
    }
    if rollout.hold {
        return Admission::closed(AdmissionReason::Held);
    }
    if rollout.names_no_one() {
        return Admission::open(AdmissionReason::NamesNoOne);
    }
    if let Some(organization) = check.organization
        && rollout.orgs.iter().flatten().any(|o| o == organization)
    {
        return Admission::open(AdmissionReason::Organization {
            organization: organization.to_owned(),
        });
    }
    let percent = rollout.percent.unwrap_or(0);
    if rollout.percent.is_some() && check.bucket.is_some_and(|b| b.within(percent)) {
        return Admission::open(AdmissionReason::WithinPercent { percent });
    }
    Admission::closed(AdmissionReason::HeldBack { percent })
}
