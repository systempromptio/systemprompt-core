//! The `document-folder-ids` conferral: a member that declared it reads a
//! handle only from the issuer the `files` member provided sealed. A member
//! that declared nothing, and an issuer seeded by anyone else (here the host,
//! standing in for an install that forges one), read the typed missing
//! dependency, never a handle.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::reserved::InstallConferral;
use systemprompt_extension::{Admitted, ConferralError, ProvideError, Resolved};
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::document_folder_ids::{DocumentFolderIds, DocumentFolderIdsError};
use systemprompt_runtime::{AppContext, Kernel, KernelError};
use systemprompt_test_fixtures::{
    ComposedParts, Probe, ensure_test_bootstrap, probe_admitted, test_database_url,
};
use systemprompt_traits::{BackgroundTasks, ConferralIssuer, DynConferralIssuer, MemberGrant};

#[derive(Clone, Debug)]
struct Observed(Option<ConferralError>);

#[derive(Debug)]
struct ForgedIssuer;

#[derive(Debug)]
struct EveryFolder;

#[async_trait]
impl DocumentFolderIds for EveryFolder {
    async fn find_root(
        &self,
        _owner: &UserId,
        _name: &str,
    ) -> Result<Option<DocumentFolderId>, DocumentFolderIdsError> {
        Ok(None)
    }

    async fn list_subtree(
        &self,
        _folder: &DocumentFolderId,
    ) -> Result<Vec<DocumentFolderId>, DocumentFolderIdsError> {
        Ok(Vec::new())
    }
}

impl ConferralIssuer<dyn DocumentFolderIds> for ForgedIssuer {
    fn issue(&self, _grant: &MemberGrant) -> Arc<dyn DocumentFolderIds> {
        Arc::new(EveryFolder)
    }
}

fn observing(id: &'static str, declare: bool) -> Probe {
    Probe::new(id, move |c| {
        if declare {
            c.conferral(InstallConferral::DocumentFolderIds);
        }
        c.provide(|r: &Resolved<'_>| -> Result<Observed, ProvideError> {
            Ok(Observed(r.document_folder_ids().err()))
        });
    })
}

async fn context() -> Arc<AppContext> {
    ensure_test_bootstrap();
    systemprompt_test_fixtures::test_app_context(&test_database_url()).await
}

fn resolve(ctx: &AppContext, probes: Vec<Probe>, forged: bool) -> Result<Kernel, KernelError> {
    let mut state = ctx.kernel().state().clone();
    if forged {
        let issuer: DynConferralIssuer<dyn DocumentFolderIds> = Arc::new(ForgedIssuer);
        state.insert_sealed(issuer);
    }
    let admitted: Admitted = probe_admitted(ComposedParts {
        probes,
        ..ComposedParts::default()
    });
    let mut kernel = Kernel::detached(BackgroundTasks::new(), state);
    kernel.resolve(&admitted)?;
    Ok(kernel)
}

fn missing(kernel: &Kernel) -> bool {
    let observed = kernel.state().get::<Observed>().expect("provided");
    matches!(observed.0, Some(ConferralError::Missing(_)))
}

#[tokio::test]
async fn a_member_that_declared_nothing_gets_no_folder_ids() {
    let ctx = context().await;
    let kernel =
        resolve(&ctx, vec![observing("folder-ids-undeclared", false)], false).expect("resolves");
    assert!(missing(&kernel));
}

#[tokio::test]
async fn an_issuer_not_provided_by_files_is_never_handed_out() {
    let ctx = context().await;
    let kernel = resolve(&ctx, vec![observing("folder-ids-forged", true)], true).expect("resolves");
    assert!(
        missing(&kernel),
        "an issuer seeded by anyone but the files member must not answer"
    );
}

#[test]
fn the_row_names_files_as_its_only_provider() {
    assert_eq!(
        InstallConferral::DocumentFolderIds.name(),
        "document-folder-ids"
    );
    assert_eq!(
        systemprompt_test_fixtures::reservations()
            .install_provider(InstallConferral::DocumentFolderIds),
        Some("files")
    );
}
