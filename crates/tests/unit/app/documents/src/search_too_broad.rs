use axum::response::IntoResponse;
use systemprompt_documents::http::error::DocumentsHttpError;
use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::error::SEARCH_TOO_BROAD;
use systemprompt_traits::RepositoryError;

fn database_error(sqlstate: &str) -> RepositoryError {
    RepositoryError::Database {
        sqlstate: Some(sqlstate.to_owned()),
        source: Box::new(std::io::Error::other("statement failed")),
    }
}

fn status(error: DocumentsError) -> u16 {
    DocumentsHttpError::from(error)
        .into_response()
        .status()
        .as_u16()
}

#[test]
fn a_search_cancelled_by_its_statement_timeout_is_a_client_error_saying_it_is_too_broad() {
    let error = DocumentsError::from_search(database_error("57014"));
    assert!(
        matches!(error, DocumentsError::InvalidParams { detail } if detail == SEARCH_TOO_BROAD),
        "{error:?}"
    );
    assert_eq!(status(error), 400);
}

#[test]
fn any_other_search_failure_stays_a_server_failure() {
    let error = DocumentsError::from_search(database_error("40001"));
    assert!(matches!(error, DocumentsError::Repository(_)), "{error:?}");
    assert_eq!(status(error), 500);
}
