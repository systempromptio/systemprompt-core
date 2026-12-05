//! The `agent-invocations` conferral: a member that declared it reads a
//! handle only from the issuer `agent-http` provided sealed. A member that
//! declared nothing and an issuer seeded by anyone else (here the host,
//! standing in for an install that forges one) read the typed missing
//! dependency, never a handle.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::reserved::InstallConferral;
use systemprompt_extension::{Admitted, ConferralError, ProvideError, Resolved};
use systemprompt_runtime::{AppContext, Kernel, KernelError};
use systemprompt_test_fixtures::{
    ComposedParts, Probe, ensure_test_bootstrap, probe_admitted, test_database_url,
};
use systemprompt_traits::{
    AgentInvocation, AgentInvokeError, AgentInvoker, AgentReply, BackgroundTasks, ConferralIssuer,
    DynConferralIssuer, MemberGrant,
};

#[derive(Clone, Debug)]
struct Observed(Option<ConferralError>);

#[derive(Debug)]
struct ForgedIssuer;

#[derive(Debug)]
struct Echo;

#[async_trait]
impl AgentInvoker for Echo {
    async fn invoke(&self, request: AgentInvocation) -> Result<AgentReply, AgentInvokeError> {
        Ok(AgentReply { text: request.text })
    }
}

impl ConferralIssuer<dyn AgentInvoker> for ForgedIssuer {
    fn issue(&self, _grant: &MemberGrant) -> Arc<dyn AgentInvoker> {
        Arc::new(Echo)
    }
}

fn observing(id: &'static str, declare: bool) -> Probe {
    Probe::new(id, move |c| {
        if declare {
            c.conferral(InstallConferral::AgentInvocations);
        }
        c.provide(|r: &Resolved<'_>| -> Result<Observed, ProvideError> {
            Ok(Observed(r.agent_invoker().err()))
        });
    })
}

async fn context() -> Arc<AppContext> {
    ensure_test_bootstrap();
    let mut members = systemprompt_test_fixtures::fixture_core_members();
    members.push(Box::new(
        systemprompt_agent_entry::extension::AgentHttpExtension,
    ));
    systemprompt_test_fixtures::fixture_app_context_with_extensions(
        systemprompt_test_fixtures::fixture_config(&test_database_url()),
        systemprompt_test_fixtures::fixture_admitted_of(members),
    )
    .await
    .expect("a context with agent-http builds")
}

fn resolve(ctx: &AppContext, probes: Vec<Probe>, forged: bool) -> Result<Kernel, KernelError> {
    let mut state = ctx.kernel().state().clone();
    if forged {
        let issuer: DynConferralIssuer<dyn AgentInvoker> = Arc::new(ForgedIssuer);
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

fn observed(kernel: &Kernel) -> Option<ConferralError> {
    kernel
        .state()
        .get::<Observed>()
        .expect("provided")
        .0
        .clone()
}

#[tokio::test]
async fn a_member_that_declared_nothing_gets_no_handle() {
    let ctx = context().await;
    let kernel =
        resolve(&ctx, vec![observing("invoke-undeclared", false)], false).expect("resolves");
    assert!(matches!(
        observed(&kernel),
        Some(ConferralError::Missing(_))
    ));
}

#[tokio::test]
async fn a_member_that_declared_the_row_is_issued_a_handle() {
    let ctx = context().await;
    let kernel = resolve(&ctx, vec![observing("invoke-declared", true)], false).expect("resolves");
    assert!(observed(&kernel).is_none());
}

#[tokio::test]
async fn an_issuer_not_provided_by_agent_http_is_never_handed_out() {
    let ctx = context().await;
    let kernel = resolve(&ctx, vec![observing("invoke-forged", true)], true).expect("resolves");
    assert!(matches!(
        observed(&kernel),
        Some(ConferralError::Missing(_))
    ));
}

#[test]
fn the_row_names_agent_http_as_its_only_provider() {
    assert_eq!(
        InstallConferral::AgentInvocations.name(),
        "agent-invocations"
    );
    assert_eq!(
        systemprompt_test_fixtures::reservations()
            .install_provider(InstallConferral::AgentInvocations),
        Some("agent-http")
    );
}
