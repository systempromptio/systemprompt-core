use axum::http::StatusCode;
use axum::response::IntoResponse;
use systemprompt_brain::BrainError;
use systemprompt_brain::error::UnreplayableReason;
use systemprompt_brain_entry::http::BrainHttpError;
use systemprompt_extension::brain::RecallError;
use systemprompt_governance::authz::AuthzError;
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_identifiers::{BrainProposalId, FactKindId};
use systemprompt_models::brain::{
    BrainEventKind, ProposalStatus, StatementError, SubjectKeyError, UnknownFactStatus,
};
use systemprompt_traits::RepositoryError;

fn key_of(error: BrainHttpError) -> (Option<String>, String) {
    let api = error.into_inner();
    (api.error_key.clone(), api.message.clone())
}

#[test]
fn invalid_subject_and_statement_are_422_with_their_keys() {
    let subject = BrainError::Subject(SubjectKeyError::Shape {
        input: "bad subject".to_owned(),
    });
    let status = BrainHttpError::from(subject).into_response().status();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let oversized = BrainError::Subject(SubjectKeyError::IdLength { len: 300 });
    let (key, _) = key_of(BrainHttpError::from(oversized));
    assert_eq!(key.as_deref(), Some("invalid_subject"));

    let (key, _) = key_of(BrainHttpError::from(BrainError::Statement(
        StatementError::MissingField {
            field: "owner".to_owned(),
        },
    )));
    assert_eq!(key.as_deref(), Some("invalid_statement"));

    let (key, _) = key_of(BrainHttpError::from(BrainError::InvalidFields {
        kind: FactKindId::try_new("decision").unwrap(),
        reason: "field price is not declared".to_owned(),
    }));
    assert_eq!(key.as_deref(), Some("invalid_fields"));
}

#[test]
fn an_unknown_proposal_is_404() {
    let id = BrainProposalId::new("00000000-0000-4000-8000-0000000000b1");
    let error = BrainHttpError::from(BrainError::ProposalNotFound(id));
    let (key, message) = key_of(error);
    assert_eq!(key.as_deref(), Some("proposal_not_found"));
    assert!(message.contains("proposal"), "{message}");
}

#[test]
fn replay_without_a_replay_service_is_503_with_its_key() {
    let error = BrainHttpError::from(BrainError::ReplayUnavailable);
    let status = BrainHttpError::from(BrainError::ReplayUnavailable)
        .into_response()
        .status();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let (key, _) = key_of(error);
    assert_eq!(key.as_deref(), Some("replay_unavailable"));
}

#[test]
fn an_unreplayable_proposal_is_422_with_its_key() {
    let id = BrainProposalId::new("00000000-0000-4000-8000-0000000000b2");
    let status = BrainHttpError::from(BrainError::ProposalUnreplayable {
        id: id.clone(),
        reason: UnreplayableReason::NoConcreteChange,
    })
    .into_response()
    .status();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (key, message) = key_of(BrainHttpError::from(BrainError::ProposalUnreplayable {
        id,
        reason: UnreplayableReason::NotOpen(ProposalStatus::Approved),
    }));
    assert_eq!(key.as_deref(), Some("proposal_unreplayable"));
    assert!(message.contains("cannot be replayed"), "{message}");
    assert!(
        message.contains("not open"),
        "the 422 names the reason: {message}"
    );
}

#[test]
fn a_repository_conflict_is_409() {
    let error = BrainError::Repository(RepositoryError::conflict("fact", "f-1", "duplicate"));
    let (key, _) = key_of(BrainHttpError::from(error));
    assert_eq!(key.as_deref(), Some("conflict"));
    let status = BrainHttpError::from(BrainError::Repository(RepositoryError::conflict(
        "fact",
        "f-1",
        "duplicate",
    )))
    .into_response()
    .status();
    assert_eq!(status, StatusCode::CONFLICT);
}

#[test]
fn a_state_conflict_is_409() {
    let conflict = || BrainError::Conflict {
        reason: "the fact has an open dispute".to_owned(),
    };
    let (key, _) = key_of(BrainHttpError::from(conflict()));
    assert_eq!(key.as_deref(), Some("brain_conflict"));
    let status = BrainHttpError::from(conflict()).into_response().status();
    assert_eq!(status, StatusCode::CONFLICT);
}

#[test]
fn invalid_repository_data_is_422() {
    let error = BrainError::Repository(RepositoryError::invalid_data("fields", "not json"));
    let (key, _) = key_of(BrainHttpError::from(error));
    assert_eq!(key.as_deref(), Some("invalid_params"));
}

#[test]
fn a_non_transient_failure_is_a_fixed_500() {
    let error = BrainError::UnknownEvent {
        kind: BrainEventKind::new("brain.mystery").unwrap(),
    };
    let status = BrainHttpError::from(error).into_response().status();
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (_, message) = key_of(BrainHttpError::from(BrainError::UnknownEvent {
        kind: BrainEventKind::new("brain.secret_detail").unwrap(),
    }));
    assert!(!message.contains("secret_detail"), "{message}");
}

#[test]
fn a_spent_budget_is_503_unavailable() {
    let (key, _) = key_of(BrainHttpError::from(BrainError::BudgetExhausted));
    assert_eq!(key.as_deref(), Some("brain_unavailable"));
}

#[test]
fn role_lookup_failure_is_a_fixed_500() {
    let error = BrainHttpError::from(AuthzError::InvalidRuleType {
        rule_type: "bogus".to_owned(),
    });
    let status = error.into_response().status();
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[test]
fn recall_failure_is_503_recall_unavailable() {
    let recall = RecallError::Repository(RepositoryError::database(std::io::Error::other("down")));
    let (key, message) = key_of(BrainHttpError::from(recall));
    assert_eq!(key.as_deref(), Some("recall_unavailable"));
    assert!(!message.contains("down"), "{message}");
}

#[test]
fn subject_status_and_id_parse_failures_are_422() {
    let cases = [
        (
            BrainHttpError::from(SubjectKeyError::Shape {
                input: "x".to_owned(),
            }),
            "invalid_subject",
        ),
        (
            BrainHttpError::from(UnknownFactStatus("dreaming".to_owned())),
            "invalid_status",
        ),
        (
            BrainHttpError::from(IdValidationError::empty("BrainFactId")),
            "invalid_id",
        ),
    ];
    for (error, expected) in cases {
        let (key, _) = key_of(error);
        assert_eq!(key.as_deref(), Some(expected));
    }
    let status = BrainHttpError::from(UnknownFactStatus("dreaming".to_owned()))
        .into_response()
        .status();
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
