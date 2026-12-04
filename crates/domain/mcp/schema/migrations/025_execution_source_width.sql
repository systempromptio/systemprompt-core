-- `mcp_tool_executions.source`, `mcp_artifacts.source` and
-- `mcp_artifacts.last_seen_source` hold `hook_<host id>`, and a host id is up
-- to 48 characters (`HostId`), so the columns are VARCHAR(53): the width the
-- CHECK of migration 024 admits. Widening a VARCHAR rewrites no row and
-- rebuilds no index. PostgreSQL refuses to change the type of a column a view
-- reads, so the two views over `source` are dropped first and the dependent
-- schema phase lays them down again on the same boot.
DROP VIEW IF EXISTS report_mcp_tool_executions;
DROP VIEW IF EXISTS tool_call_ledger;
ALTER TABLE mcp_tool_executions ALTER COLUMN source TYPE VARCHAR(53);
ALTER TABLE mcp_artifacts ALTER COLUMN source TYPE VARCHAR(53);
ALTER TABLE mcp_artifacts ALTER COLUMN last_seen_source TYPE VARCHAR(53);
