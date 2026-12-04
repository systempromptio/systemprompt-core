#![allow(clippy::all)]

use systemprompt_config::SkillConfigValidator;
use systemprompt_manifest::validators::{
    DomainConfig, DomainConfigError, ValidationConfigProvider,
};
use systemprompt_manifest::{Config, ServicesConfig};
use systemprompt_test_fixtures::fixture_config;
use systemprompt_traits::ConfigProvider;

struct StubConfig {
    skills_path: Option<String>,
}

impl ConfigProvider for StubConfig {
    fn get(&self, key: &str) -> Option<String> {
        if key == "skills_path" {
            self.skills_path.clone()
        } else {
            None
        }
    }

    fn database_url(&self) -> &str {
        "postgres://u:p@localhost/db"
    }

    fn system_path(&self) -> &str {
        "/tmp"
    }

    fn api_port(&self) -> u16 {
        8080
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn config_with_path(path: &str) -> ValidationConfigProvider {
    let config = Config {
        skills_path: path.to_owned(),
        ..fixture_config("postgres://u:p@localhost/db")
    };
    ValidationConfigProvider::new(config, ServicesConfig::default())
}

fn config_without_path() -> StubConfig {
    StubConfig { skills_path: None }
}

fn valid_skill_yaml() -> &'static str {
    "id: my-skill\nname: My Skill\ndescription: A test skill\n"
}

#[test]
fn skill_validator_domain_id() {
    let v = SkillConfigValidator::new();
    assert_eq!(v.domain_id(), "skills");
}

#[test]
fn skill_validator_priority() {
    let v = SkillConfigValidator::new();
    assert_eq!(v.priority(), 25);
}

#[test]
fn skill_validator_default_is_same_as_new() {
    let v1 = SkillConfigValidator::new();
    let v2 = SkillConfigValidator::default();
    assert_eq!(v1.domain_id(), v2.domain_id());
    assert_eq!(v1.priority(), v2.priority());
}

#[test]
fn load_succeeds_with_skills_path() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
}

#[test]
fn load_errors_without_the_pre_loaded_services() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v = SkillConfigValidator::new();
    let cfg = StubConfig {
        skills_path: Some(tmp.path().to_string_lossy().into_owned()),
    };

    let err = v.load(&cfg).unwrap_err();
    assert!(
        matches!(err, DomainConfigError::LoadError { .. }),
        "got: {err:?}"
    );
}

#[test]
fn load_errors_when_skills_path_not_in_config() {
    let mut v = SkillConfigValidator::new();
    let cfg = config_without_path();

    let err = v.load(&cfg).unwrap_err();
    assert!(
        matches!(err, DomainConfigError::SkillsPathNotConfigured),
        "got: {err:?}"
    );
}

#[test]
fn validate_before_load_errors() {
    let v = SkillConfigValidator::new();
    let err = v.validate().unwrap_err();
    assert!(
        matches!(err, DomainConfigError::ValidationError { .. }),
        "got: {err:?}"
    );
}

#[test]
fn validate_empty_skills_dir_returns_clean_report() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();
    assert!(
        !report.has_errors(),
        "expected no errors, got: {:?}",
        report.errors
    );
}

#[test]
fn validate_skills_dir_does_not_exist() {
    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path("/nonexistent/skills/path");

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();
    assert!(report.has_errors(), "expected errors for missing dir");
    let msg = &report.errors[0].message;
    assert!(
        msg.contains("does not exist") || msg.contains("not exist"),
        "got: {msg}"
    );
}

#[test]
fn validate_skill_dir_missing_config_yaml() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("my-skill");
    std::fs::create_dir(&skill_dir).unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(
        report.has_errors(),
        "expected error for missing config.yaml"
    );
    let msgs: Vec<_> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("config.yaml") || m.contains("Missing")),
        "got: {msgs:?}"
    );
}

#[test]
fn validate_skill_dir_with_invalid_config_yaml() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("bad-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(skill_dir.join("config.yaml"), b": invalid: yaml::: [[[").unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(
        report.has_errors(),
        "expected error for invalid config.yaml"
    );
}

#[test]
fn validate_skill_dir_missing_content_file() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("my-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(skill_dir.join("config.yaml"), valid_skill_yaml()).unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(
        report.has_errors(),
        "expected error for missing content file"
    );
    let msgs: Vec<_> = report.errors.iter().map(|e| e.message.as_str()).collect();
    assert!(
        msgs.iter()
            .any(|m| m.contains("not found") || m.contains("Content file")),
        "got: {msgs:?}"
    );
}

#[test]
fn validate_skill_dir_with_valid_skill() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("good-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(skill_dir.join("config.yaml"), valid_skill_yaml()).unwrap();
    std::fs::write(skill_dir.join("index.md"), b"# My Skill content").unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(
        !report.has_errors(),
        "expected no errors, got: {:?}",
        report.errors
    );
}

#[test]
fn validate_non_directory_entries_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("readme.txt"), b"not a skill dir").unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(
        !report.has_errors(),
        "files should be skipped: {:?}",
        report.errors
    );
}

#[test]
fn validate_mixed_valid_and_invalid_skills() {
    let tmp = tempfile::tempdir().unwrap();

    let good_dir = tmp.path().join("good-skill");
    std::fs::create_dir(&good_dir).unwrap();
    std::fs::write(good_dir.join("config.yaml"), valid_skill_yaml()).unwrap();
    std::fs::write(good_dir.join("index.md"), b"content").unwrap();

    let bad_dir = tmp.path().join("bad-skill");
    std::fs::create_dir(&bad_dir).unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    assert!(report.has_errors(), "expected errors from bad-skill");
}

#[cfg(unix)]
#[test]
fn validate_skill_dir_unreadable_config_yaml_reports_read_error() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let skill_dir = temp.path().join("locked_skill");
    std::fs::create_dir_all(&skill_dir).unwrap();
    let config_path = skill_dir.join("config.yaml");
    std::fs::write(&config_path, "id: locked\n").unwrap();
    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o000)).unwrap();

    let mut validator = systemprompt_config::SkillConfigValidator::new();
    validator
        .load(&config_with_path(temp.path().to_str().unwrap()))
        .unwrap();
    let report = validator.validate().unwrap();

    std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].field, "skills.locked_skill");
    assert!(
        report.errors[0].message.contains("Cannot read config.yaml"),
        "{}",
        report.errors[0].message
    );
}

#[test]
fn validate_skill_with_unknown_host_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("my-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(
        skill_dir.join("config.yaml"),
        "id: my-skill\nname: My Skill\ndescription: A test skill\nhosts: [claude-code, codex-desktop-x]\n",
    )
    .unwrap();
    std::fs::write(skill_dir.join("index.md"), "# body").unwrap();

    let mut v = SkillConfigValidator::new();
    let cfg = config_with_path(&tmp.path().to_string_lossy());

    v.load(&cfg).unwrap();
    let report = v.validate().unwrap();

    let host_errors: Vec<_> = report
        .errors
        .iter()
        .filter(|e| e.message.contains("unknown host id `codex-desktop-x`"))
        .collect();
    assert_eq!(host_errors.len(), 1, "got: {:?}", report.errors);
}

#[test]
fn validate_skill_naming_a_host_the_instance_does_not_declare_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("my-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(
        skill_dir.join("config.yaml"),
        "id: my-skill\nname: My Skill\ndescription: A test skill\nhosts: [claud-code, cowork]\n",
    )
    .unwrap();
    std::fs::write(skill_dir.join("index.md"), "# body").unwrap();

    let mut v = SkillConfigValidator::new();
    v.load(&config_with_path(&tmp.path().to_string_lossy()))
        .unwrap();
    let report = v.validate().unwrap();

    assert_eq!(report.errors.len(), 1, "got: {:?}", report.errors);
    assert_eq!(report.errors[0].field, "skills.my-skill.hosts");
    assert!(
        report.errors[0].message.contains("claud-code"),
        "{}",
        report.errors[0].message
    );
}

#[test]
fn validate_skill_naming_declared_hosts_and_cowork_is_clean() {
    let tmp = tempfile::tempdir().unwrap();
    let skill_dir = tmp.path().join("my-skill");
    std::fs::create_dir(&skill_dir).unwrap();
    std::fs::write(
        skill_dir.join("config.yaml"),
        "id: my-skill\nname: My Skill\ndescription: A test skill\nhosts: [claude-code, codex-cli, cowork]\n",
    )
    .unwrap();
    std::fs::write(skill_dir.join("index.md"), "# body").unwrap();

    let mut v = SkillConfigValidator::new();
    v.load(&config_with_path(&tmp.path().to_string_lossy()))
        .unwrap();
    let report = v.validate().unwrap();

    assert!(!report.has_errors(), "got: {:?}", report.errors);
}
