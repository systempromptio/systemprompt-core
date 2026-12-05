//! The `document-grants` conferral: a member that declared it reads a
//! handle only from the issuer the `documents` member provided sealed. A
//! member that declared nothing and an issuer seeded by anyone else (here the
//! host, standing in for an install that forges one) read the typed missing
//! dependency, never a handle.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::reserved::InstallConferral;
use systemprompt_extension::{Admitted, ConferralError, ProvideError, Resolved};
use systemprompt_models::document_grants::{
    ConferredShare, DocumentGrantTarget, DocumentGrants, DocumentGrantsError, GrantCaller, GrantId,
    GrantRecord,
};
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
struct GrantsEverything;

#[async_trait]
impl DocumentGrants for GrantsEverything {
    async fn share(
        &self,
        _caller: &GrantCaller,
        _share: ConferredShare,
    ) -> Result<GrantRecord, DocumentGrantsError> {
        Err(DocumentGrantsError::Disabled)
    }

    async fn revoke(
        &self,
        _caller: &GrantCaller,
        _target: &DocumentGrantTarget,
        _grant: GrantId,
    ) -> Result<(), DocumentGrantsError> {
        Ok(())
    }

    async fn list(
        &self,
        _caller: &GrantCaller,
        _target: &DocumentGrantTarget,
    ) -> Result<Vec<GrantRecord>, DocumentGrantsError> {
        Ok(Vec::new())
    }
}

impl ConferralIssuer<dyn DocumentGrants> for ForgedIssuer {
    fn issue(&self, _grant: &MemberGrant) -> Arc<dyn DocumentGrants> {
        Arc::new(GrantsEverything)
    }
}

fn observing(id: &'static str, declare: bool) -> Probe {
    Probe::new(id, move |c| {
        if declare {
            c.conferral(InstallConferral::DocumentGrants);
        }
        c.provide(|r: &Resolved<'_>| -> Result<Observed, ProvideError> {
            Ok(Observed(r.document_grants().err()))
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
        let issuer: DynConferralIssuer<dyn DocumentGrants> = Arc::new(ForgedIssuer);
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
async fn a_member_that_declared_nothing_gets_no_handle() {
    let ctx = context().await;
    let kernel =
        resolve(&ctx, vec![observing("grants-undeclared", false)], false).expect("resolves");
    assert!(missing(&kernel));
}

#[tokio::test]
async fn an_issuer_not_provided_by_documents_is_never_handed_out() {
    let ctx = context().await;
    let kernel = resolve(&ctx, vec![observing("grants-forged", true)], true).expect("resolves");
    assert!(
        missing(&kernel),
        "an issuer seeded by anyone but the documents member must not act for a user"
    );
}

#[test]
fn the_row_names_documents_as_its_only_provider() {
    assert_eq!(InstallConferral::DocumentGrants.name(), "document-grants");
    assert_eq!(
        systemprompt_test_fixtures::reservations()
            .install_provider(InstallConferral::DocumentGrants),
        Some("documents")
    );
}
