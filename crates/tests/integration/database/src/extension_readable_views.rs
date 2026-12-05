//! Every view in `scripts/extension-readable-views.txt` exists after a fresh
//! install and exposes exactly the published columns, in order.

use systemprompt_test_fixtures::DisposableDb;

const SURFACE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../../scripts/extension-readable-views.txt"
));

fn published() -> Vec<(&'static str, Vec<&'static str>)> {
    SURFACE
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut parts = line.split('|');
            let view = parts.next().expect("view name");
            let columns = parts.nth(1).expect("column list");
            (view, columns.split(',').map(str::trim).collect())
        })
        .collect()
}

#[tokio::test]
async fn published_views_expose_exactly_their_listed_columns() {
    let surfaces = published();
    assert!(
        surfaces.iter().any(|(view, _)| *view == "ai_request_facts")
            && surfaces
                .iter()
                .any(|(view, _)| *view == "tool_execution_facts"),
        "the list names both core read surfaces"
    );

    let database = DisposableDb::with_schema("extension_readable_views").await;
    let pool = database.test_pool().await;
    let raw = pool.write_pool();
    for (view, expected) in surfaces {
        let is_view: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.views \
             WHERE table_schema = current_schema() AND table_name = $1)",
        )
        .bind(view)
        .fetch_one(&*raw)
        .await
        .expect("view lookup");
        assert!(is_view, "{view} is installed as a view");

        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = $1 \
             ORDER BY ordinal_position",
        )
        .bind(view)
        .fetch_all(&*raw)
        .await
        .expect("view columns");
        assert_eq!(columns, expected, "{view} columns");
    }
}
