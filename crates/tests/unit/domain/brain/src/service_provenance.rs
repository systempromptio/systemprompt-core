//! A fact's provenance as the fact views answer it: the sources-view row and
//! its name, the named origin and the person, each name read from the subject
//! store and absent when it holds none.

use std::collections::BTreeMap;

use systemprompt_brain::service::{provenance, provenance_keys, source_of, source_views};
use systemprompt_identifiers::{DocumentId, DocumentRevisionId, SessionId, UserId};
use systemprompt_manifest::profile::BrainCaptureProfile;
use systemprompt_models::brain::{FactSource, SourceClass, SubjectKey};

fn document() -> FactSource {
    FactSource::Document {
        document_id: DocumentId::new("doc-1"),
        revision_id: DocumentRevisionId::new("rev-1"),
        span: None,
    }
}

#[test]
fn a_document_fact_names_its_source_row_and_the_document() {
    let names = BTreeMap::from([(
        SubjectKey::new("document", "doc-1"),
        "Pricing policy".to_owned(),
    )]);
    let got = provenance(&document(), &names);
    assert_eq!(got.source_id, "document");
    assert_eq!(got.source_name, "Documents");
    assert_eq!(got.origin_name.as_deref(), Some("Pricing policy"));
    assert_eq!(got.by, None);
    assert_eq!(got.by_name, None);
}

#[test]
fn a_session_fact_names_its_owner_when_the_store_holds_the_name() {
    let source = FactSource::Session {
        session_id: SessionId::new("sess-1"),
        owner: UserId::new("user-1"),
    };
    assert_eq!(
        provenance_keys(&source),
        vec![SubjectKey::new("user", "user-1")]
    );
    let named = provenance(
        &source,
        &BTreeMap::from([(SubjectKey::new("user", "user-1"), "Ada".to_owned())]),
    );
    assert_eq!(named.source_id, "session");
    assert_eq!(named.by, Some(UserId::new("user-1")));
    assert_eq!(named.by_name.as_deref(), Some("Ada"));
    let unnamed = provenance(&source, &BTreeMap::new());
    assert_eq!(unnamed.by, Some(UserId::new("user-1")));
    assert_eq!(unnamed.by_name, None);
}

#[test]
fn an_external_fact_names_its_system_and_counts_under_external() {
    let source = FactSource::External {
        system: "salesforce".to_owned(),
        reference: "0061".to_owned(),
    };
    let got = provenance(&source, &BTreeMap::new());
    assert_eq!(got.source_id, "external");
    assert_eq!(got.origin_name.as_deref(), Some("salesforce"));
    assert!(provenance_keys(&source).is_empty());
}

#[test]
fn every_origin_counts_under_a_source_row_the_sources_view_answers_by_name() {
    let rows = source_views(&BrainCaptureProfile::default(), &[], &[]);
    for class in [
        SourceClass::Document,
        SourceClass::Comment,
        SourceClass::Session,
        SourceClass::EnteredBy,
        SourceClass::External,
        SourceClass::Run,
        SourceClass::Aggregate,
    ] {
        let (id, name) = source_of(class);
        let row = rows.iter().find(|row| row.id == id).unwrap();
        assert_eq!(row.name, name);
        assert_ne!(row.name, row.id);
    }
}
