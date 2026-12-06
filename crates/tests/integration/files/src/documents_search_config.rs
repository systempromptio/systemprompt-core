use std::sync::Arc;

use systemprompt_files::documents::service::SearchConfigError;
use systemprompt_files::{DocumentSearchConfig, DocumentsConfig};
use tempfile::TempDir;

use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, allow, harness_configured,
};

async fn configured(text_config: &str) -> Harness {
    let config = DocumentsConfig {
        enabled: true,
        search: DocumentSearchConfig {
            text_config: text_config.to_owned(),
        },
        ..DocumentsConfig::default()
    };
    harness_configured(
        allow(),
        GroupSource::new(&[]),
        Arc::new(TempDir::new().expect("tempdir")),
        RoleDirectory::default(),
        config,
    )
    .await
}

#[tokio::test]
async fn an_installed_text_search_configuration_passes_the_boot_check() {
    configured("english")
        .await
        .service
        .verify_search_config()
        .await
        .expect("english is installed");
}

#[tokio::test]
async fn a_well_formed_but_uninstalled_configuration_fails_the_boot_check_by_name() {
    let error = configured("no_such_text_config")
        .await
        .service
        .verify_search_config()
        .await
        .expect_err("not installed");
    assert!(
        matches!(&error, SearchConfigError::Missing { name } if name == "no_such_text_config"),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .contains("files.documents.search.textConfig")
    );
}
