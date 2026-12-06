use systemprompt_extension::reserved::{
    KERNEL_PATHS, ReservedPath, ReservedReach, nested_rows_are_bounded, nested_under_another_owner,
};

fn live_table() -> Vec<ReservedPath> {
    systemprompt_test_fixtures::reservations()
        .paths()
        .copied()
        .collect()
}

const KERNEL_MCP: ReservedPath = ReservedPath {
    owner: "kernel",
    path: "/api/v1/mcp",
    reach: ReservedReach::Prefix,
};

fn member_row(reach: ReservedReach) -> ReservedPath {
    ReservedPath {
        owner: "mcp-http",
        path: "/api/v1/mcp/registry",
        reach,
    }
}

#[test]
fn every_row_nested_under_another_owners_row_is_bounded() {
    let table = live_table();
    assert!(nested_rows_are_bounded(KERNEL_PATHS));
    assert!(nested_rows_are_bounded(&table));
    for entry in table
        .iter()
        .filter(|entry| nested_under_another_owner(entry, &table))
    {
        assert_ne!(
            entry.reach,
            ReservedReach::Prefix,
            "{} is nested under another owner's row",
            entry.path
        );
    }
}

#[test]
fn the_live_table_holds_nested_member_rows() {
    let table = live_table();
    let nested: Vec<&str> = table
        .iter()
        .filter(|entry| entry.owner != "kernel")
        .filter(|entry| nested_under_another_owner(entry, &table))
        .map(|entry| entry.path)
        .collect();
    assert!(nested.contains(&"/api/v1/core/contexts"));
    assert!(nested.contains(&"/api/v1/admin/notifications"));
    assert!(!nested.contains(&"/api/v1/mcp/registry"));
}

#[test]
fn a_nested_prefix_row_is_refused() {
    let table = [KERNEL_MCP, member_row(ReservedReach::Prefix)];
    assert!(!nested_rows_are_bounded(&table));
}

#[test]
fn a_nested_exact_or_subtree_row_is_accepted() {
    for reach in [ReservedReach::Exact, ReservedReach::Subtree] {
        let table = [KERNEL_MCP, member_row(reach)];
        assert!(nested_rows_are_bounded(&table));
    }
}

#[test]
fn a_member_prefix_row_outside_kernel_rows_is_accepted() {
    let table = [
        KERNEL_MCP,
        ReservedPath {
            owner: "marketplace-http",
            path: "/api/v1/marketplace",
            reach: ReservedReach::Prefix,
        },
    ];
    assert!(nested_rows_are_bounded(&table));
}

#[test]
fn a_row_under_an_exact_kernel_row_is_not_nested() {
    let kernel = ReservedPath {
        owner: "kernel",
        path: "/api/v1",
        reach: ReservedReach::Exact,
    };
    assert!(!nested_under_another_owner(
        &member_row(ReservedReach::Prefix),
        &[kernel]
    ));
}

#[test]
fn a_prefix_row_nested_under_another_members_row_is_refused() {
    let table = [
        ReservedPath {
            owner: "marketplace-http",
            path: "/api/v1/marketplace",
            reach: ReservedReach::Prefix,
        },
        ReservedPath {
            owner: "files-http",
            path: "/api/v1/marketplace/files",
            reach: ReservedReach::Prefix,
        },
    ];
    assert!(nested_under_another_owner(&table[1], &table));
    assert!(!nested_rows_are_bounded(&table));
}

#[test]
fn a_kernel_prefix_row_nested_under_a_members_row_is_refused() {
    let table = [
        ReservedPath {
            owner: "content-http",
            path: "/api/v1/content",
            reach: ReservedReach::Subtree,
        },
        ReservedPath {
            owner: "kernel",
            path: "/api/v1/content/internal",
            reach: ReservedReach::Prefix,
        },
    ];
    assert!(!nested_rows_are_bounded(&table));
}

#[test]
fn a_prefix_row_nested_under_its_own_owners_row_is_accepted() {
    let table = [
        ReservedPath {
            owner: "analytics-http",
            path: "/api/v1/analytics",
            reach: ReservedReach::Prefix,
        },
        ReservedPath {
            owner: "analytics-http",
            path: "/api/v1/analytics/events",
            reach: ReservedReach::Prefix,
        },
    ];
    assert!(!nested_under_another_owner(&table[1], &table));
    assert!(nested_rows_are_bounded(&table));
}
