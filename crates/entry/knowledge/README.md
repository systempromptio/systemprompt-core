# systemprompt-knowledge-entry

The knowledge base entry surface: the routes under `/api/v1/knowledge` and
`/api/v1/knowledge/admin` (feature `http`), the knowledge MCP tools
(feature `mcp`), and the typed client the desktop and phone link
(feature `client`, no server dependency) with an in-memory fake for view and
host tests.

The routes and tools call a `KnowledgeBackend` (feature `backend`), the port
the `systemprompt-knowledge` services implement.
