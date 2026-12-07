//! Tests for extension error types.

use systemprompt_extension::admitted_purge::PurgeAdmissionError;
use systemprompt_extension::error::{ExtensionConfigError, LoaderError, SchemaFault};
use systemprompt_identifiers::ExtensionId;

#[test]
fn test_loader_error_missing_dependency_display() {
    let err = LoaderError::MissingDependency {
        extension: ExtensionId::new("blog"),
        dependency: ExtensionId::new("auth"),
    };
    let msg = err.to_string();
    assert!(msg.contains("blog"));
    assert!(msg.contains("auth"));
    assert!(msg.contains("requires dependency"));
}

#[test]
fn test_loader_error_duplicate_extension_display() {
    let err = LoaderError::DuplicateExtension(ExtensionId::new("auth"));
    let msg = err.to_string();
    assert!(msg.contains("auth"));
    assert!(msg.contains("already registered"));
}

#[test]
fn test_loader_error_missing_provider_display() {
    let err = LoaderError::missing_provider::<u32>(ExtensionId::new("payment"));
    let msg = err.to_string();
    assert!(msg.contains("payment"));
    assert!(msg.contains("initialize"));
}

#[test]
fn test_loader_error_schema_installation_failed_display() {
    let err = LoaderError::SchemaInstallationStepFailed {
        extension: ExtensionId::new("users"),
        context: "Validate required columns".to_string(),
        source: Box::new(SchemaFault::MissingColumn {
            column: "email".to_string(),
            table: "public.users".to_string(),
        }),
    };
    let msg = systemprompt_test_fixtures::error_chain(&err);
    assert!(msg.contains("users"));
    assert!(msg.contains("'email' not found in table 'public.users'"));
    assert!(msg.contains("schema"));
}

#[test]
fn test_loader_error_config_validation_failed_display() {
    let err = LoaderError::ConfigValidationFailed {
        extension: ExtensionId::new("smtp"),
        source: ExtensionConfigError::InvalidValue {
            key: "host".to_string(),
            message: "must not be empty".to_string(),
        },
    };
    let msg = err.to_string();
    assert!(msg.contains("smtp"));
    assert!(msg.contains("'host'"));
    assert!(msg.contains("Configuration validation"));
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn test_loader_error_router_build_failed_display() {
    let err = LoaderError::RouterBuildFailed {
        extension: ExtensionId::new("bad-ext"),
        source: systemprompt_extension::ExtensionStateError::NotReady,
    };
    let msg = err.to_string();
    assert!(msg.contains("bad-ext"));
    assert!(msg.contains("routers"));
    assert!(std::error::Error::source(&err).is_some());
}

#[test]
fn test_loader_error_circular_dependency_display() {
    let err = LoaderError::DependencyCycle {
        chain: "a -> b -> c -> a".to_string(),
    };
    let msg = err.to_string();
    assert!(msg.contains("a -> b -> c -> a"));
    assert!(msg.contains("Dependency cycle"));
}

#[test]
fn test_config_error_invalid_value_display() {
    let err = ExtensionConfigError::InvalidValue {
        key: "port".to_string(),
        message: "must be a positive integer".to_string(),
    };
    let msg = err.to_string();
    assert!(msg.contains("port"));
    assert!(msg.contains("must be a positive integer"));
}

#[test]
fn test_config_error_parse_error_display() {
    let err = ExtensionConfigError::ParseError {
        source: "invalid JSON at line 5".into(),
    };
    let msg = err.to_string();
    assert!(msg.contains("invalid JSON at line 5"));
    assert!(msg.contains("parse"));
}

#[test]
fn test_config_error_schema_validation_display() {
    let err = ExtensionConfigError::SchemaValidation("missing required property 'name'".into());
    let msg = err.to_string();
    assert!(msg.contains("missing required property"));
    assert!(msg.contains("Schema validation"));
}

#[test]
fn test_loader_error_variant_matching() {
    let errors = vec![
        LoaderError::MissingDependency {
            extension: ExtensionId::new("a"),
            dependency: ExtensionId::new("b"),
        },
        LoaderError::DuplicateExtension(ExtensionId::new("c")),
        LoaderError::missing_provider::<u32>(ExtensionId::new("d")),
        LoaderError::SchemaInstallationStepFailed {
            extension: ExtensionId::new("e"),
            context: "retirement".to_string(),
            source: Box::new(SchemaFault::RetirementWithoutIfExists {
                statement: "DROP VIEW v".to_string(),
            }),
        },
        LoaderError::ConfigValidationFailed {
            extension: ExtensionId::new("f"),
            source: ExtensionConfigError::InvalidValue {
                key: "port".to_string(),
                message: "msg".to_string(),
            },
        },
        LoaderError::RouterBuildFailed {
            extension: ExtensionId::new("g"),
            source: systemprompt_extension::ExtensionStateError::NotReady,
        },
        LoaderError::DependencyCycle {
            chain: "x -> y -> x".to_string(),
        },
        LoaderError::MigrationStepFailed {
            extension: ExtensionId::new("i"),
            context: "Failed to record migration".to_string(),
            source: "connection reset".into(),
        },
        LoaderError::MigrationSlotReused {
            extension: ExtensionId::new("j"),
            version: 34,
            stored_name: "knowledge_bank".to_string(),
            current_name: "skill_invocation_view".to_string(),
        },
        LoaderError::MigrationReferencesDeclarativeObject {
            extension: ExtensionId::new("k"),
            migration: "012_view_dependency.sql".to_string(),
            kind: "view".to_string(),
            object: "current_items".to_string(),
            how: "FROM reference".to_string(),
        },
        LoaderError::MigrationTogglesTriggerByName {
            extension: ExtensionId::new("l"),
            migration: "020_toggle.sql".to_string(),
            table: "events".to_string(),
            trigger: "events_audit".to_string(),
        },
        LoaderError::DanglingTriggerRoutine {
            trigger: "events_audit".to_string(),
            table: "events".to_string(),
            function: "audit_event".to_string(),
            relation: "retired_table".to_string(),
        },
        LoaderError::MigrationChecksumDrift {
            extension: ExtensionId::new("m"),
            version: 7,
            name: "007_edited".to_string(),
            stored_checksum: "aaaa".to_string(),
            current_checksum: "bbbb".to_string(),
        },
        LoaderError::ProvideFailed {
            extension: ExtensionId::new("p"),
            source: systemprompt_extension::ExtensionStateError::NotReady,
        },
        LoaderError::UnmetStateRequirement {
            extension: ExtensionId::new("u"),
            type_name: "Absent",
        },
        LoaderError::CoreRecordClaimedByInstall {
            kind: "table",
            name: "users".to_string(),
            owner: ExtensionId::new("acme"),
        },
        LoaderError::OrphanTakeoverRefused {
            member: ExtensionId::new("web"),
            table: "legacy_payments".to_string(),
            recorded_owner: ExtensionId::new("payments"),
            reason: systemprompt_extension::OrphanTakeoverRefusal::OwnerCompiled,
        },
        LoaderError::SchemaInstallSuperseded {
            release: "0.86.0".to_string(),
            recorded: "0.87.0".to_string(),
            unmet: vec!["table schema_install".to_string()],
        },
        LoaderError::PurgeAdmission(PurgeAdmissionError::EmptyPredicate {
            member: ExtensionId::new("q"),
            table: "notes".to_string(),
        }),
    ];

    for err in errors {
        match &err {
            LoaderError::MissingDependency {
                extension,
                dependency,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!dependency.as_str().is_empty());
            },
            LoaderError::DuplicateExtension(id) | LoaderError::RequiredExtensionDisabled(id) => {
                assert!(!id.as_str().is_empty());
            },
            LoaderError::DisabledDependency {
                extension,
                dependency,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!dependency.as_str().is_empty());
            },
            LoaderError::MissingProvider { extension, source } => {
                assert!(!extension.as_str().is_empty());
                assert!(!source.type_name().is_empty());
            },
            LoaderError::InitializationStepFailed { extension, .. }
            | LoaderError::ProvideFailed { extension, .. }
            | LoaderError::RouterBuildFailed { extension, .. } => {
                assert!(!extension.as_str().is_empty());
            },
            LoaderError::UnmetStateRequirement {
                extension,
                type_name,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!type_name.is_empty());
            },
            LoaderError::SchemaInstallationStepFailed {
                extension, context, ..
            }
            | LoaderError::MigrationStepFailed {
                extension, context, ..
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!context.is_empty());
            },
            LoaderError::MigrationReferencesDeclarativeObject {
                extension,
                migration,
                kind,
                object,
                how,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!migration.is_empty());
                assert!(!kind.is_empty());
                assert!(!object.is_empty());
                assert!(!how.is_empty());
            },
            LoaderError::ConfigValidationFailed { extension, .. } => {
                assert!(!extension.as_str().is_empty());
            },
            LoaderError::DependencyCycle { chain } => {
                assert!(!chain.is_empty());
            },
            LoaderError::CoreRecordClaimedByInstall { kind, name, owner } => {
                assert!(!kind.is_empty());
                assert!(!name.is_empty());
                assert!(!owner.as_str().is_empty());
            },
            LoaderError::PurgeAdmission(source) => {
                assert!(source.to_string().contains("notes"));
            },
            LoaderError::ReassignmentTargetRefused { member, table, .. } => {
                assert!(!member.as_str().is_empty());
                assert!(!table.is_empty());
            },
            LoaderError::OrphanTakeoverRefused {
                member,
                table,
                recorded_owner,
                ..
            } => {
                assert!(!member.as_str().is_empty());
                assert!(!table.is_empty());
                assert!(!recorded_owner.as_str().is_empty());
            },
            LoaderError::SchemaInstallSuperseded {
                release, recorded, ..
            } => {
                assert!(!release.is_empty());
                assert!(!recorded.is_empty());
            },
            LoaderError::CrossExtensionAlterUndeclared { extension, table } => {
                assert!(!extension.as_str().is_empty());
                assert!(!table.is_empty());
            },
            LoaderError::DuplicateTableOwner {
                table,
                extension_a,
                extension_b,
            } => {
                assert!(!table.is_empty());
                assert!(!extension_a.as_str().is_empty());
                assert!(!extension_b.as_str().is_empty());
            },
            LoaderError::CrossExtensionTableNotOwned { extension, table } => {
                assert!(!extension.as_str().is_empty());
                assert!(!table.is_empty());
            },
            LoaderError::SeedInsertNotIdempotent { extension, seed } => {
                assert!(!extension.as_str().is_empty());
                assert!(!seed.is_empty());
            },
            LoaderError::InvalidSeedStatement {
                extension,
                seed,
                statement,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!seed.is_empty());
                assert!(!statement.is_empty());
            },
            LoaderError::SeedFailed {
                extension,
                seed,
                context,
                ..
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!seed.is_empty());
                assert!(!context.is_empty());
            },
            LoaderError::MigrationNotReversible { extension, .. } => {
                assert!(!extension.as_str().is_empty());
            },
            LoaderError::MigrationSlotReused {
                extension,
                stored_name,
                current_name,
                ..
            } => {
                assert!(!extension.as_str().is_empty());
                // Both names carry the whole point of the error: a slot is
                // reused, so the message has to say which migration already
                // holds it and which one is trying to. One name alone leaves
                // the reader hunting for a file that no longer exists.
                assert!(!stored_name.is_empty());
                assert!(!current_name.is_empty());
                assert_ne!(stored_name, current_name);
            },
            LoaderError::MigrationTogglesTriggerByName {
                extension,
                migration,
                table,
                trigger,
            } => {
                assert!(!extension.as_str().is_empty());
                assert!(!migration.is_empty());
                assert!(!table.is_empty());
                assert!(!trigger.is_empty());
            },
            LoaderError::DanglingTriggerRoutine {
                trigger,
                table,
                function,
                relation,
            } => {
                assert!(!trigger.is_empty());
                assert!(!table.is_empty());
                assert!(!function.is_empty());
                assert!(!relation.is_empty());
            },
            LoaderError::MigrationChecksumDrift {
                extension,
                stored_checksum,
                current_checksum,
                ..
            } => {
                assert!(!extension.as_str().is_empty());
                assert_ne!(stored_checksum, current_checksum);
            },
        }
    }
}

#[test]
fn test_config_error_variant_matching() {
    let errors = vec![
        ExtensionConfigError::InvalidValue {
            key: "key".to_string(),
            message: "msg".to_string(),
        },
        ExtensionConfigError::ParseError {
            source: "parse error".into(),
        },
        ExtensionConfigError::SchemaValidation("schema error".into()),
    ];

    for err in errors {
        match &err {
            ExtensionConfigError::InvalidValue { key, message } => {
                assert!(!key.is_empty());
                assert!(!message.is_empty());
            },
            ExtensionConfigError::ParseError { source } => {
                assert!(!source.to_string().is_empty());
            },
            ExtensionConfigError::SchemaValidation(source) => {
                assert!(!source.to_string().is_empty());
            },
        }
    }
}
