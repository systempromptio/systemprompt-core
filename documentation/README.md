# systemprompt-core documentation

Technical documentation for [systemprompt-core](https://systemprompt.io), a self-hosted, source-available engine
for running governed AI agents (A2A agents, MCP servers, OAuth2/OIDC, and a provider
gateway) on infrastructure you control.

This set is committed with the repository and versioned alongside it. Implementation references identify the source for each documented surface. It is the external counterpart to the
local-only engineering notes kept elsewhere in the repository, which are not published.

## Start here

- **New to systemprompt-core?** Read [overview.md](overview.md), then follow
  [getting-started.md](getting-started.md) to build, configure, and run it.
- **Evaluating it?** [overview.md](overview.md) for scope and fit, then
  [security/](security/) for the threat model, compliance mapping, and stability contract.
- **Operating it?** [guides/deploy-production.md](guides/deploy-production.md) and
  [guides/operate.md](guides/operate.md), with [reference/configuration.md](reference/configuration.md);
  [guides/services-bundles.md](guides/services-bundles.md) and [guides/vault-secrets.md](guides/vault-secrets.md)
  decouple the services tree and secrets from the image.
- **Building on it?** [concepts/](concepts/) for the model, then
  [guides/authoring-extensions.md](guides/authoring-extensions.md),
  [guides/marketplace-authoring.md](guides/marketplace-authoring.md), and [reference/](reference/).

## Layout

The set follows four documentation modes — learning, tasks, reference, and explanation.

### Tutorial & overview
- [overview.md](overview.md) — what it is, capabilities, deployment model, glossary.
- [getting-started.md](getting-started.md) — install → configure → run → first request.

### Concepts (explanation)
- [concepts/architecture.md](concepts/architecture.md) — layered crates, data flow, lifecycle.
- [concepts/authentication.md](concepts/authentication.md) — OAuth2/OIDC, JWT, scopes, authz hook.
- [concepts/a2a-protocol.md](concepts/a2a-protocol.md) — agents, tasks, contexts, streaming.
- [concepts/mcp.md](concepts/mcp.md) — MCP servers, registry, signed manifests.
- [guides/mcp-toolsets.md](guides/mcp-toolsets.md) — one MCP server declared in YAML: toolsets, per-tool access, the generic host.
- [guides/deferred-tools.md](guides/deferred-tools.md) — an agent's eager tools, deferred tool groups, `tool_search` and per-session activation.
- [concepts/gateway.md](concepts/gateway.md) — the provider-facing proxy and its controls.
- [concepts/extensions.md](concepts/extensions.md) — the compile-time extension model.
- [concepts/config-authority.md](concepts/config-authority.md) — declared configuration files projected into the database: authority, audit, the writer token, the export runbook.
- [documents.md](documents.md) — the shared document store: versioned Office, OpenDocument and text documents, grants, MCP tools, HTTP API and bridge Drive sync.
- [notifications.md](notifications.md) — notifications and subscriptions: attention levels, streams, rules, digests, receipts, the YAML declarations, HTTP API, bridge inbox and the `documents_inbox` MCP tool.
- [concepts/brain-recall.md](concepts/brain-recall.md) — the brain's recall path as an architecture: components, one new-turn recall end to end, invariants, what is measured, known limits.
- [brain.md](brain.md) — the brain: revisioned organisational memory captured from documents and comments, recalled into gateway requests; the `services/brain/` declarations, profile, HTTP API, MCP tools, headers, jobs and extension seams.
- [issues.md](issues.md) — bug and feedback reports from users and agents: folding by fingerprint, attachments, triage, visibility, the MCP tools, HTTP API and CLI.

### Guides (how-to)
- [guides/configure.md](guides/configure.md) — write and manage a profile.
- [guides/deploy-production.md](guides/deploy-production.md) — HA, backup, DR, key rotation, air-gap.
- [guides/operate.md](guides/operate.md) — health, metrics, logging, troubleshooting, upgrades.
- [guides/upgrading-0.73.md](guides/upgrading-0.73.md) — upgrade a deployment from 0.72 to 0.73.
- [guides/upgrading-0.74.md](guides/upgrading-0.74.md) — upgrade a deployment from 0.73 to 0.74.
- [guides/upgrading-0.75.md](guides/upgrading-0.75.md) — upgrade a deployment from 0.74 to 0.75.
- [guides/upgrading-0.88.md](guides/upgrading-0.88.md) — upgrade a deployment and its extensions from 0.87 to 0.88.
- [guides/database-connections.md](guides/database-connections.md) — connection budgeting, per-role pool sizing, PgBouncer.
- [guides/authoring-extensions.md](guides/authoring-extensions.md) — build an extension.
- [guides/marketplace-authoring.md](guides/marketplace-authoring.md) — author a marketplace in Claude Code format and import it.
- [guides/services-bundles.md](guides/services-bundles.md) — package, sign, publish and compose services bundles.
- [guides/vault-secrets.md](guides/vault-secrets.md) — load secrets from Vault or OpenBao KV v2.
- [guides/configure-providers.md](guides/configure-providers.md) — wire AI providers to the gateway.

### Training & certification
- [training/README.md](training/README.md) — the partner certification programme: seven business pillars, credentials, partner tiers and the benefits each pillar delivers.

### Reference
- [reference/configuration.md](reference/configuration.md) — the full profile schema.
- [reference/http-api.md](reference/http-api.md) — every HTTP endpoint, with auth and errors.
- [reference/cli.md](reference/cli.md) — the `systemprompt` command tree.
- [reference/feature-flags.md](reference/feature-flags.md) — the facade feature matrix.
- [reference/compatibility.md](reference/compatibility.md) — provider, protocol, and runtime versions.

### Security & compliance
- [security/threat-model.md](security/threat-model.md) — STRIDE analysis and residual risk.
- [security/compliance-control-matrix.md](security/compliance-control-matrix.md) — HIPAA / SOC 2 / ISO 27001 mappings, with questionnaire pre-answers.
- [security/stability-contract.md](security/stability-contract.md) — stable vs. tracking surface, versioning, deprecation.
- [security/outbound-egress-controls.md](security/outbound-egress-controls.md) — the two-layer SSRF guard, its exemptions, and which surface uses which layer.
- [security/rfi-readiness-audit.md](security/rfi-readiness-audit.md) — implementation evidence and deployment requirements for security reviews.

For a vendor evaluation, start with the compliance control matrix; it answers most standard
security-questionnaire questions and cites the supporting code paths. Use the referenced source and deployment configuration to verify applicable controls.

Contact: **ed@systemprompt.io** for licensing, security, and RFI correspondence.

## License

systemprompt-core is distributed under the Business Source License 1.1 (BUSL-1.1):
source-available for evaluation, development, and non-production use; production use
requires a commercial licence. Each version converts to Apache-2.0 four years after
publication. See the repository [LICENSE](../LICENSE).
