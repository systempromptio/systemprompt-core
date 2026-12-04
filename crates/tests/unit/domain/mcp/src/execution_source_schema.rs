//! Schema pin for the execution source.
//!
//! `mcp_tool_executions.source` and `mcp_artifacts.source` are CHECK
//! constraints: the three server vantage points by name, and the hook of any
//! host as a `hook_<snake_case host id>` pattern. The tool usage report leaves
//! out the rows a host's built-in tools are recorded under with the same names
//! and the same pattern. If a list or the pattern drifts from what
//! `ExecutionSource` writes, an insert fails or a built-in tool is reported as
//! an MCP server; these tests fail first, against the base schema (fresh
//! installs), the migrations (established databases) and the report queries.

use systemprompt_models::mcp::ExecutionSource;

const EXECUTIONS_SCHEMA: &str =
    include_str!("../../../../../domain/mcp/schema/mcp_tool_executions.sql");
const ARTIFACTS_SCHEMA: &str = include_str!("../../../../../domain/mcp/schema/mcp_artifacts.sql");
const MIGRATION_008: &str =
    include_str!("../../../../../domain/mcp/schema/migrations/008_artifact_narrow_waist.sql");
const MIGRATION_023: &str = include_str!(
    "../../../../../domain/mcp/schema/migrations/023_execution_source_hook_harness.sql"
);
const MIGRATION_024: &str =
    include_str!("../../../../../domain/mcp/schema/migrations/024_execution_source_open.sql");
const REPORT_LIST: &str =
    include_str!("../../../../../domain/mcp/src/repository/usage_report/list.rs");
const REPORT_DETAIL: &str =
    include_str!("../../../../../domain/mcp/src/repository/usage_report/detail.rs");

const REPORT_EXCLUSION: &str = "server_name NOT IN (";
const HOOK_REGEX: &str = "'^hook_[a-z][a-z0-9_]{0,47}$'";
const HOOK_PATTERN: &str = "source ~ '^hook_[a-z][a-z0-9_]{0,47}$'";
const REPORT_HOOK_EXCLUSION: &str = "AND server_name !~ '^hook_[a-z][a-z0-9_]{0,47}$'";
const SERVER_SOURCES: [&str; 3] = ["in_process", "proxy", "gateway"];
const HOST_OWNED_HOOK_SOURCES: [&str; 1] = ["hook_harness"];

fn list_after<'a>(sql: &'a str, anchor: &str) -> &'a str {
    let start = sql
        .find(anchor)
        .unwrap_or_else(|| panic!("{anchor} missing"));
    let rest = &sql[start..];
    let open = rest.find("IN (").expect("IN (");
    let close = rest[open..].find(')').expect(")");
    &rest[open..open + close]
}

fn assert_list_is(list: &str, expected: &[&str], what: &str) {
    for source in expected {
        assert!(
            list.contains(&format!("'{source}'")),
            "{source} missing from {what}"
        );
    }
    assert_eq!(
        list.matches('\'').count() / 2,
        expected.len(),
        "{what} has extra values"
    );
}

fn matches_hook_pattern(source: &str) -> bool {
    let Some(id) = source.strip_prefix("hook_") else {
        return false;
    };
    let mut chars = id.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && id.len() <= 48
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn fixed_sources() -> Vec<String> {
    ExecutionSource::FIXED
        .iter()
        .map(|source| source.as_str().to_owned())
        .collect()
}

#[test]
fn every_fixed_source_is_admitted_by_every_check() {
    for (sql, anchor, what) in [
        (
            EXECUTIONS_SCHEMA,
            "CHECK (source IN (",
            "mcp_tool_executions base schema",
        ),
        (
            ARTIFACTS_SCHEMA,
            "CHECK (source IN (",
            "mcp_artifacts base schema",
        ),
        (
            MIGRATION_024,
            "ADD CONSTRAINT mcp_tool_executions_source_widened",
            "mcp_tool_executions in migration 024",
        ),
        (
            MIGRATION_024,
            "ADD CONSTRAINT mcp_artifacts_source_widened",
            "mcp_artifacts in migration 024",
        ),
    ] {
        assert_list_is(list_after(sql, anchor), &SERVER_SOURCES, what);
        let check = &sql[sql.find(anchor).expect("anchor")..];
        let check = &check[..check.find(';').expect("statement end")];
        assert!(
            check.contains(HOOK_PATTERN),
            "{what} lacks the hook pattern"
        );
    }
    for source in ExecutionSource::FIXED {
        let stored = source.as_str();
        assert!(
            SERVER_SOURCES.contains(&stored) || matches_hook_pattern(stored),
            "{stored} is admitted by neither the names nor the pattern"
        );
    }
}

#[test]
fn migration_023_is_history_naming_every_source_of_its_day() {
    let mut day: Vec<String> = fixed_sources();
    day.extend(HOST_OWNED_HOOK_SOURCES.map(str::to_owned));
    let day: Vec<&str> = day.iter().map(String::as_str).collect();
    for anchor in [
        "ADD CONSTRAINT mcp_tool_executions_source_widened",
        "ADD CONSTRAINT mcp_artifacts_source_widened",
    ] {
        assert_list_is(list_after(MIGRATION_023, anchor), &day, "migration 023");
    }
    for anchor in [
        "ADD CONSTRAINT mcp_tool_executions_source_check",
        "ADD CONSTRAINT mcp_artifacts_source_check",
    ] {
        assert!(
            !list_after(MIGRATION_008, anchor).contains("'hook_harness'"),
            "008 is history; hook_harness arrived in 023"
        );
    }
}

#[test]
fn the_wider_check_takes_the_name_the_base_schema_gives_it() {
    for table in ["mcp_tool_executions", "mcp_artifacts"] {
        assert!(
            MIGRATION_024.contains(&format!(
                "RENAME CONSTRAINT {table}_source_widened TO {table}_source_check;"
            )),
            "{table}: an upgraded database must name the check as a fresh install does"
        );
    }
}

#[test]
fn the_report_exclusion_is_the_check_pattern() {
    assert!(HOOK_PATTERN.ends_with(HOOK_REGEX));
    assert!(REPORT_HOOK_EXCLUSION.ends_with(HOOK_REGEX));
}

#[test]
fn the_usage_report_leaves_out_every_source_as_a_server_name() {
    let mut lists = 0;
    for (code, file) in [(REPORT_LIST, "list.rs"), (REPORT_DETAIL, "detail.rs")] {
        for (at, _) in code.match_indices(REPORT_EXCLUSION) {
            let what = format!("usage_report/{file} at byte {at}");
            let rest = &code[at..];
            assert_list_is(list_after(rest, REPORT_EXCLUSION), &SERVER_SOURCES, &what);
            let next_line = rest.lines().nth(1).expect("line after the list").trim();
            assert_eq!(
                next_line, REPORT_HOOK_EXCLUSION,
                "{what} lacks the hook pattern"
            );
            lists += 1;
        }
    }
    assert_eq!(lists, 7, "six list orders and the overview totals");
    for (code, file) in [(REPORT_LIST, "list.rs"), (REPORT_DETAIL, "detail.rs")] {
        assert!(
            !code.contains("'hook_"),
            "usage_report/{file} names a hook source instead of matching the pattern"
        );
    }
}

#[test]
fn every_hook_source_is_left_out_of_the_report() {
    for source in fixed_sources() {
        assert!(
            SERVER_SOURCES.contains(&source.as_str()) || matches_hook_pattern(&source),
            "{source} would be reported as an MCP server"
        );
    }
    for source in HOST_OWNED_HOOK_SOURCES {
        assert!(matches_hook_pattern(source), "{source} would be reported");
    }
}

#[test]
fn a_host_owned_hook_source_is_left_out_of_the_report() {
    let stored = ExecutionSource::parse("hook_fixture_host").expect("host-owned hook source");
    assert!(matches_hook_pattern(stored.as_str()));
    assert!(!matches_hook_pattern("hookfixture"));
    assert!(!matches_hook_pattern("hook_Fixture"));
    assert!(!matches_hook_pattern("github_server"));
}
