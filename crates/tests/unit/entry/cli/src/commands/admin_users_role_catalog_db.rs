//! `admin users role assign` accepts the built-in roles plus every role an
//! admitted member declares with `Contributions::role`, and refuses any
//! other name.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use clap::Parser;
use systemprompt_cli::{CommandContext, EnvOverrides};
use systemprompt_extension::cli::{CliConfig, OutputFormat};
use systemprompt_extension::contribute::ContributionSink;
use systemprompt_extension::{
    ContributionError, Contributions, Extension, ExtensionMetadata, ExtensionRole,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_identity_entry::cli::users::{
    self, UsersCommands, assignable_role_names, check_assignable_roles,
};
use systemprompt_models::authz::CatalogRoleNames;
use systemprompt_test_fixtures::{test_app_context, test_database_url};
use uuid::Uuid;

struct BrainMember;

impl Extension for BrainMember {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: "brain-member",
            name: "Brain",
            version: "1.0.0",
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.role(ExtensionRole::new(
            "brain_editor",
            "Brain editor",
            "Curates team memory",
        ));
        Ok(())
    }
}

fn catalog_of(member: &dyn Extension) -> CatalogRoleNames {
    let mut sink = ContributionSink::default();
    member
        .contribute(&mut Contributions::__new(
            ExtensionId::new(member.metadata().id),
            &mut sink,
        ))
        .expect("the member contributes");
    assert!(sink.take_errors().is_empty());
    CatalogRoleNames::new(sink.roles().iter().map(|role| role.name.clone()).collect())
}

fn roles(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn a_role_a_member_declares_is_assignable_beside_the_built_in_ones() {
    let catalog = catalog_of(&BrainMember);
    check_assignable_roles(&roles(&["brain_editor", "user"]), &catalog).expect("assignable");
    check_assignable_roles(&roles(&["admin", "anonymous"]), &catalog).expect("built in");
    assert_eq!(
        assignable_role_names(&catalog),
        roles(&["admin", "user", "anonymous", "brain_editor"])
    );
}

#[test]
fn a_name_no_member_declares_is_refused_with_the_valid_names() {
    let catalog = catalog_of(&BrainMember);
    let err = check_assignable_roles(&roles(&["user", "brain_admin"]), &catalog).unwrap_err();
    assert_eq!(err.role, "brain_admin");
    assert!(err.to_string().contains("brain_editor"), "{err}");

    let empty = CatalogRoleNames::default();
    assert!(check_assignable_roles(&roles(&["brain_editor"]), &empty).is_err());
}

#[derive(Debug, Parser)]
struct UsersHarness {
    #[command(subcommand)]
    cmd: UsersCommands,
}

async fn ctx() -> CommandContext {
    crate::boot_ctx::with_app_boot(
        CliConfig::new()
            .with_interactive(false)
            .with_output_format(OutputFormat::Json),
        EnvOverrides::default(),
        test_app_context(&test_database_url()).await,
    )
}

#[tokio::test]
async fn the_command_refuses_a_role_the_composition_does_not_declare() {
    let ctx = ctx().await;
    let user = format!("no-user-{}", Uuid::new_v4().simple());
    let cmd = UsersHarness::try_parse_from([
        "users",
        "role",
        "assign",
        user.as_str(),
        "--roles",
        "undeclared_role",
    ])
    .unwrap()
    .cmd;
    let err = users::execute(cmd, &crate::boot_ctx::identity(&ctx))
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("Unknown role 'undeclared_role'"),
        "{err}"
    );
}
