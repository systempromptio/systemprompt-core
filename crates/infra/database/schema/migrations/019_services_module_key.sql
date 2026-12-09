-- An agent and an MCP server may share a name. Keyed by (instance_id, name),
-- the second to register replaced the first's row, so the proxy resolved the
-- MCP route to the agent's port and audience. The key names the module.
ALTER TABLE services DROP CONSTRAINT IF EXISTS services_pkey;
ALTER TABLE services ADD PRIMARY KEY (instance_id, module_name, name);
