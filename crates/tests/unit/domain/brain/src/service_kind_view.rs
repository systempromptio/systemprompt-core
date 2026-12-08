//! A declared kind as the kinds route answers it: the weight and the quota it
//! is declared with, absent when it is not named.

use std::collections::BTreeMap;

use systemprompt_brain::service::kind_view;
use systemprompt_models::brain::{ImportanceConfig, KindDecl, Materiality, RetrievalDoc};

use crate::fixtures::kind;

fn decl(id: &str) -> KindDecl {
    KindDecl {
        kind: kind(id),
        subject: "client".to_owned(),
        description: None,
        fields: BTreeMap::new(),
        topics: Vec::new(),
        statement: "{subject}".to_owned(),
        identity: vec!["subject".to_owned()],
        materiality: Materiality::default(),
        review_after_days: Some(90),
        extractor: None,
        asks: Vec::new(),
    }
}

#[test]
fn a_kind_carries_its_declared_weight_and_quota() {
    let mut importance = ImportanceConfig::default();
    importance
        .base
        .kind_weight
        .insert(kind("client_contact"), 0.9);
    let mut retrieval = RetrievalDoc::default();
    retrieval.quotas.insert(kind("client_contact"), 3);
    let view = kind_view(&decl("client_contact"), &importance, &retrieval);
    assert_eq!(view.weight, Some(0.9));
    assert_eq!(view.quota, Some(3));
    assert_eq!(view.review_after_days, Some(90));
}

#[test]
fn a_kind_not_named_in_either_declaration_reads_null() {
    let mut importance = ImportanceConfig::default();
    importance.base.kind_weight.insert(kind("decision"), 0.5);
    let mut retrieval = RetrievalDoc::default();
    retrieval.quotas.insert(kind("decision"), 2);
    let view = kind_view(&decl("client_contact"), &importance, &retrieval);
    assert_eq!(view.weight, None);
    assert_eq!(view.quota, None);
    let json = serde_json::to_value(&view).expect("serialise");
    assert!(json["weight"].is_null());
    assert!(json["quota"].is_null());
}
