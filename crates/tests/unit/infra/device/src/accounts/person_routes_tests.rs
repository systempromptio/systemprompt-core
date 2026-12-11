//! The person routes a device sends a UI session to mirror the instance's
//! `UserUi` reservation row for row: every served route whose context admits
//! a UI session is a person route, every person route is such a route, and
//! every person route covers at least one of them. The served route table is
//! the reference composition's committed baseline.

use std::collections::BTreeSet;

use systemprompt_models::bridge::person_routes::PersonRoute;

const ROUTE_TABLE: &str =
    include_str!("../../../../systemprompt/fixtures/baseline/route_table.tsv");

fn column(header: &[&str], name: &str) -> usize {
    header
        .iter()
        .position(|cell| *cell == name)
        .unwrap_or_else(|| panic!("the route table names no {name} column"))
}

fn served() -> Vec<(String, bool)> {
    let header: Vec<&str> = ROUTE_TABLE
        .lines()
        .find_map(|line| line.strip_prefix("# method\t"))
        .map(|rest| std::iter::once("method").chain(rest.split('\t')).collect())
        .expect("the route table carries its column header");
    let path = column(&header, "path");
    let context = column(&header, "context");
    ROUTE_TABLE
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            assert_eq!(cells.len(), header.len(), "{line}: a short row");
            let admits_ui = cells[context]
                .split('>')
                .any(|admitted| admitted == "UserUi");
            (cells[path].to_owned(), admits_ui)
        })
        .collect()
}

#[test]
fn every_route_that_admits_a_ui_session_is_a_person_route_and_no_other() {
    let rows = served();
    assert!(rows.iter().any(|(_, admits_ui)| *admits_ui));
    for (path, admits_ui) in &rows {
        assert_eq!(
            PersonRoute::admitting(path).is_some(),
            *admits_ui,
            "{path}: the person routes and the UserUi reservation disagree"
        );
    }
}

#[test]
fn every_person_route_covers_a_served_ui_route() {
    let covered: BTreeSet<&'static str> = served()
        .iter()
        .filter(|(_, admits_ui)| *admits_ui)
        .filter_map(|(path, _)| PersonRoute::admitting(path))
        .map(PersonRoute::path)
        .collect();
    for route in PersonRoute::ALL {
        assert!(covered.contains(route.path()), "{route:?} serves nothing");
    }
}

#[test]
fn the_revocation_route_is_exact_and_the_document_routes_cover_their_subpaths() {
    assert_eq!(
        PersonRoute::admitting("/api/v1/core/oauth/revoke"),
        Some(PersonRoute::Revoke)
    );
    assert_eq!(PersonRoute::admitting("/api/v1/core/oauth/revoke/x"), None);
    assert_eq!(
        PersonRoute::admitting("/api/v1/documents/doc-1/proposals?x=1"),
        Some(PersonRoute::Documents)
    );
    for refused in [
        "/api/v1/core/oauth/token",
        "/api/v1/documents-archive",
        "/api/v1/uploads/../users",
        "/api/v1/document-folders/%2E%2E/x",
        "/api/v1/documents/a%2fb",
        "/api/v1/documents/.\t./admin/users",
        "/api/v1/documents/.\n./admin",
        "/api/v1/documents/ ../admin",
        "/api/v1/documents\\..\\admin",
        "/api/v1/documents/%252e%252e/admin",
        "/api/v1/documents/%252E%252E/admin",
        "/api/v1/documents/a%25b",
        "/api/v1/documents/%2E%2E/admin",
        "/api/v1/documents/%2e%2E/admin",
        "/api/v1/uploads/x\\y",
        "/api/v1/documents/..;/admin/users",
        "/api/v1/documents;jsessionid=1/x",
        "/api/v1/documents/doc-1\t",
        "\t/api/v1/documents/doc-1",
        "/api/v1/documents/doc-1\n",
        "/api/v1/docu\nments/doc-1",
        "https://elsewhere.example/api/v1/documents/doc-1",
        "http://elsewhere.example/api/v1/core/oauth/revoke",
        "//elsewhere.example/api/v1/documents/doc-1",
        "",
    ] {
        assert_eq!(PersonRoute::admitting(refused), None, "{refused}");
    }
}

#[test]
fn a_documents_outside_sharing_and_transfer_routes_are_person_routes() {
    for admitted in [
        "/api/v1/documents/doc-1/public-links",
        "/api/v1/documents/doc-1/public-links/link-1",
        "/api/v1/documents/doc-1/invites",
        "/api/v1/documents/doc-1/invites/invite-1",
        "/api/v1/documents/doc-1/grants?grant_id=user%3Aa",
        "/api/v1/documents/doc-1/transfer",
    ] {
        assert_eq!(
            PersonRoute::admitting(admitted),
            Some(PersonRoute::Documents),
            "{admitted}"
        );
    }
}
