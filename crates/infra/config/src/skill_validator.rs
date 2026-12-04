//! `DomainConfig` implementation that validates the on-disk skill
//! catalog referenced by `skills_path`. A skill's `hosts` must name hosts
//! the instance's host catalog declares, read from the pre-loaded services
//! configuration.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_manifest::validators::validation_report::{ValidationIssue, ValidationReport};
use systemprompt_manifest::validators::{
    DomainConfig, DomainConfigError, ValidationConfigProvider,
};
use systemprompt_manifest::{DiskSkillConfig, SKILL_CONFIG_FILENAME};
use systemprompt_models::bridge::host::HostCatalog;
use systemprompt_traits::ConfigProvider;

#[derive(Debug, Default)]
pub struct SkillConfigValidator {
    skills_path: Option<String>,
    hosts: Option<HostCatalog>,
}

impl SkillConfigValidator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl DomainConfig for SkillConfigValidator {
    fn domain_id(&self) -> &'static str {
        "skills"
    }

    fn priority(&self) -> u32 {
        25
    }

    fn load(&mut self, config: &dyn ConfigProvider) -> Result<(), DomainConfigError> {
        let skills_path = config
            .get("skills_path")
            .ok_or(DomainConfigError::SkillsPathNotConfigured)?;

        let provider = config
            .as_any()
            .downcast_ref::<ValidationConfigProvider>()
            .ok_or_else(|| DomainConfigError::LoadError {
                message: "Expected ValidationConfigProvider with pre-loaded configs".into(),
            })?;

        self.skills_path = Some(skills_path);
        self.hosts = Some(provider.services_config().host_catalog());
        Ok(())
    }

    fn validate(&self) -> Result<ValidationReport, DomainConfigError> {
        let mut report = ValidationReport::new("skills");

        let skills_path =
            self.skills_path
                .as_ref()
                .ok_or_else(|| DomainConfigError::ValidationError {
                    message: "Skills path not set".into(),
                })?;
        let hosts = self
            .hosts
            .as_ref()
            .ok_or_else(|| DomainConfigError::ValidationError {
                message: "Host catalog not loaded".into(),
            })?;

        let skills_dir = Path::new(skills_path);
        if !skills_dir.exists() {
            report.add_error(
                ValidationIssue::new("skills_path", "Skills directory does not exist")
                    .with_path(skills_dir)
                    .with_suggestion("Create the skills directory or update skills_path in config"),
            );
            return Ok(report);
        }

        let entries = std::fs::read_dir(skills_dir).map_err(|source| DomainConfigError::Io {
            context: "Cannot read skills directory".to_owned(),
            source,
        })?;

        for entry in entries {
            let entry = entry.map_err(|source| DomainConfigError::Io {
                context: "Cannot read directory entry".to_owned(),
                source,
            })?;
            validate_skill_entry(&entry, hosts, &mut report);
        }

        Ok(report)
    }
}

fn validate_skill_entry(
    entry: &std::fs::DirEntry,
    hosts: &HostCatalog,
    report: &mut ValidationReport,
) {
    if !entry.path().is_dir() {
        return;
    }

    let dir_name = entry.file_name().to_string_lossy().to_string();
    let config_path = entry.path().join(SKILL_CONFIG_FILENAME);

    if !config_path.exists() {
        report.add_error(
            ValidationIssue::new(
                format!("skills.{dir_name}"),
                format!("Missing {SKILL_CONFIG_FILENAME}"),
            )
            .with_path(&config_path)
            .with_suggestion("Add a config.yaml with id, name, and description"),
        );
        return;
    }

    let config_text = match std::fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(e) => {
            report.add_error(
                ValidationIssue::new(
                    format!("skills.{dir_name}"),
                    format!("Cannot read {SKILL_CONFIG_FILENAME}: {e}"),
                )
                .with_path(&config_path),
            );
            return;
        },
    };

    let config: DiskSkillConfig = match serde_yaml::from_str(&config_text) {
        Ok(cfg) => cfg,
        Err(e) => {
            report.add_error(
                ValidationIssue::new(
                    format!("skills.{dir_name}"),
                    format!("Invalid {SKILL_CONFIG_FILENAME}: {e}"),
                )
                .with_path(&config_path)
                .with_suggestion("Ensure config.yaml has required fields: id, name, description"),
            );
            return;
        },
    };

    if let Err(unknown) = config.validate_hosts(hosts) {
        report.add_error(
            ValidationIssue::new(format!("skills.{dir_name}.hosts"), unknown.to_string())
                .with_path(&config_path)
                .with_suggestion(
                    "Name a host the instance declares: a bridge host or a host_owned external agent",
                ),
        );
    }

    let content_file = config.content_file();
    let content_path = entry.path().join(content_file);
    if !content_path.exists() {
        report.add_error(
            ValidationIssue::new(
                format!("skills.{dir_name}.file"),
                format!("Content file '{content_file}' not found"),
            )
            .with_path(&content_path)
            .with_suggestion("Create the content file or update the file field in config.yaml"),
        );
    }
}
