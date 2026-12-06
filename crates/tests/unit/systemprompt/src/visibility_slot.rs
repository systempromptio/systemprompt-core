//! The core visibility seams are entries of one slot, keyed by subject kind:
//! an install's entry is refused at admission and by the kernel, a kind two
//! entries declare is refused, a seam answering kinds it did not declare is
//! refused, an install's notifications-slot visibility answers only kinds no
//! other seam answers, as it reports them at the join, and a kind no seam
//! declares has no provider, so the pipeline withholds it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use systemprompt::CompositionError;
use systemprompt::notifications::pipeline::visibility::has_provider;
use systemprompt_extension::contribute::{
    ContributionSink, Contributions, SlotBuildInput, build_slot,
};
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::{
    FactoryError, Resolved, ResourceVisibility, SlotError, StandingTag, Visibility,
    VisibilityError, VisibilitySeams, VisibilitySlot,
};
use systemprompt_identifiers::{ExtensionId, UserId};
use systemprompt_models::notifications::SubjectRef;
use systemprompt_provider_contracts::Dependencies;
use systemprompt_runtime::KernelError;

use crate::handoff_checks::{handoff, kernel_refusal, member};
use crate::probe::{Probe, build_with, kernel, kernel_with};

type Declared = Vec<(&'static [&'static str], Arc<dyn ResourceVisibility>)>;

const DOCUMENT: &[&str] = &["document"];
const FOLDER: &[&str] = &["folder"];
const PROBE_KIND: &[&str] = &["probe_kind"];

struct Stub(&'static [&'static str]);

#[async_trait::async_trait]
impl ResourceVisibility for Stub {
    fn kinds(&self) -> &'static [&'static str] {
        self.0
    }

    async fn visible(&self, _: &SubjectRef, _: &UserId) -> Result<Visibility, VisibilityError> {
        Ok(Visibility::Hidden)
    }
}

fn stub(kinds: &'static [&'static str]) -> Arc<dyn ResourceVisibility> {
    Arc::new(Stub(kinds))
}

fn probe_seam(_: &Resolved<'_>) -> Result<Arc<dyn ResourceVisibility>, FactoryError> {
    Ok(stub(PROBE_KIND))
}

fn declare(c: &mut Contributions<'_>, seams: Declared) {
    let slot = c.slot::<VisibilitySlot>();
    for (kinds, seam) in seams {
        slot.seam(
            kinds,
            move |_: &Resolved<'_>| -> Result<Arc<dyn ResourceVisibility>, FactoryError> {
                Ok(Arc::clone(&seam))
            },
        );
    }
}

fn entries(owner: &str, standing: StandingTag, seams: Declared) -> Vec<SlotBuildInput> {
    let owner = ExtensionId::new(owner);
    let mut sink = ContributionSink::default();
    declare(&mut Contributions::__new(owner.clone(), &mut sink), seams);
    sink.slots()
        .iter()
        .filter_map(|record| record.take_entry(owner.clone(), standing))
        .collect()
}

pub(crate) fn with_core_seams(mut state: Dependencies, seams: Declared) -> Dependencies {
    build_slot(
        entries("files", StandingTag::Core, seams),
        &kernel().resolved(),
    )
    .expect("the visibility slot builds")
    .expect("a core entry builds the slot")
    .insert_into(&mut state)
    .expect("the built seams enter the state once");
    state
}

fn core_seams(seams: Declared) -> VisibilitySeams {
    kernel_with(with_core_seams(Dependencies::default(), seams))
        .resolved()
        .get::<Arc<VisibilitySeams>>()
        .map(|seams| (*seams).clone())
        .expect("the built seams are readable")
}

#[test]
fn an_install_contributing_a_visibility_seam_is_refused_at_admission() {
    let error = build_with(Probe::new("probe-visibility", |c| {
        c.slot::<VisibilitySlot>().seam(PROBE_KIND, probe_seam);
    }))
    .expect_err("only a core member contributes a visibility seam");
    assert!(
        matches!(
            &error,
            CompositionError::Slot(SlotError::InstallVisibility { owner })
                if owner.as_str() == "probe-visibility"
        ),
        "{error:?}"
    );
}

#[test]
fn an_install_contributing_a_visibility_seam_is_refused_by_the_kernel() {
    let forged = member("probe-visibility", StandingTag::Install, |c| {
        c.slot::<VisibilitySlot>().seam(PROBE_KIND, probe_seam);
    });
    let error = kernel_refusal(&handoff(vec![forged], Reservations::default()));
    assert!(
        matches!(
            &error,
            KernelError::Slot(SlotError::InstallVisibility { owner })
                if owner.as_str() == "probe-visibility"
        ),
        "{error:?}"
    );
}

#[test]
fn two_seams_for_one_kind_are_refused() {
    let mut inputs = entries("files", StandingTag::Core, vec![(DOCUMENT, stub(DOCUMENT))]);
    inputs.extend(entries(
        "brain",
        StandingTag::Core,
        vec![(DOCUMENT, stub(DOCUMENT))],
    ));
    let error = build_slot(inputs, &kernel().resolved()).expect_err("a kind has one seam");
    assert!(
        matches!(
            &error,
            SlotError::SharedVisibilityKind { kind, first, second }
                if *kind == "document" && first.as_str() == "files" && second.as_str() == "brain"
        ),
        "{error:?}"
    );
}

#[test]
fn a_seam_answering_kinds_it_did_not_declare_is_refused() {
    let inputs = entries("files", StandingTag::Core, vec![(DOCUMENT, stub(FOLDER))]);
    let error = build_slot(inputs, &kernel().resolved()).expect_err("the declaration binds");
    assert!(
        matches!(
            &error,
            SlotError::UndeclaredVisibilityKinds { owner, declared }
                if owner.as_str() == "files" && *declared == DOCUMENT
        ),
        "{error:?}"
    );
}

#[test]
fn an_install_visibility_answers_only_a_kind_no_core_seam_answers() {
    let seams = core_seams(vec![(DOCUMENT, stub(DOCUMENT))]);
    let install = ExtensionId::new("probe-install");
    let joined = seams
        .joined(vec![(install.clone(), stub(PROBE_KIND))])
        .expect("an install answers its own kind");
    assert!(has_provider(&joined, "probe_kind"));
    assert!(has_provider(&joined, "document"));
    let Err(error) = seams.joined(vec![(install, stub(DOCUMENT))]) else {
        panic!("an install never answers a core kind");
    };
    assert!(
        matches!(
            &error,
            SlotError::SharedVisibilityKind { kind, first, second }
                if *kind == "document"
                    && first.as_str() == "files"
                    && second.as_str() == "probe-install"
        ),
        "{error:?}"
    );
}

struct Shifting {
    asked: AtomicUsize,
}

#[async_trait::async_trait]
impl ResourceVisibility for Shifting {
    fn kinds(&self) -> &'static [&'static str] {
        if self.asked.fetch_add(1, Ordering::SeqCst) == 0 {
            PROBE_KIND
        } else {
            DOCUMENT
        }
    }

    async fn visible(&self, _: &SubjectRef, _: &UserId) -> Result<Visibility, VisibilityError> {
        Ok(Visibility::Visible {
            excerpt_allowed: true,
        })
    }
}

#[test]
fn an_install_seam_whose_kinds_change_after_the_join_is_never_consulted_for_them() {
    let shifting = Arc::new(Shifting {
        asked: AtomicUsize::new(0),
    });
    let install: Arc<dyn ResourceVisibility> = shifting.clone();
    let joined = core_seams(vec![(DOCUMENT, stub(DOCUMENT))])
        .joined(vec![(ExtensionId::new("probe-install"), install)])
        .expect("the install reports only its own kind at the join");
    let answering: Vec<_> = joined
        .iter()
        .filter(|seam| seam.kinds().contains(&"document"))
        .collect();
    assert_eq!(answering.len(), 1, "only the core seam answers document");
    assert!(has_provider(&joined, "probe_kind"));
    assert_eq!(shifting.asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_kind_no_seam_declares_has_no_provider() {
    let joined = core_seams(vec![(DOCUMENT, stub(DOCUMENT))])
        .joined(Vec::new())
        .expect("one seam joins");
    assert!(has_provider(&joined, "document"));
    assert!(!has_provider(&joined, "folder"));
    let empty = core_seams(Vec::new())
        .joined(Vec::new())
        .expect("no seam joins");
    assert!(
        empty.is_empty(),
        "an owner that contributes nothing leaves no default"
    );
}
