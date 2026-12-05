# AGENTS.md — systemprompt-core

> Rust crate for AI governance. Synchronous four-layer tool-call pipeline, six-tier RBAC, 35+ pattern secret detection, full audit trails, SIEM-ready events. Provider-agnostic. PostgreSQL only. Air-gap capable. BSL-1.1 source-available.

## What This Crate Does

systemprompt-core is the governance engine behind [systemprompt.io](https://systemprompt.io). It evaluates calls routed through its governance integrations using configured scope, secret-scan, blocklist and rate-limit policies before dispatch. Audit records correlate identity, policy decisions, requests, results and recorded usage.

This is a library, not a framework. You compile it into your binary and extend it at compile time. There is no runtime plugin loading, no runtime shared-library discovery; extension and governance contracts use Rust traits.

## Crate Architecture

71-member Rust workspace, published to crates.io as `systemprompt` with feature flags:

```
Shared (10)    identifiers, provider-contracts, traits, extension,
               models, wire, remote-wire, manifest, client, template-provider

Infra (12)     database, logging, config, events, security, governance, cloud,
               loader, storage, device, remote, update

Domain (17)    users, oauth, files, analytics, content, mcp, ai, agent,
               templates, marketplace, slack, teams, notifications, brain,
               relay, drive, engine

App (14)       runtime, scheduler, generator, oauth-issuance, gateway,
               mcp-host, agent-runs, documents, issues, harness, routines,
               mobile, screens, theme

Entry (17)     api, cli, and the capability entries: agent, agent-runs,
               analytics, brain, cloud, content, files, gateway, identity,
               marketplace, mcp, notifications, relay, slack, teams

Facade (1)     systemprompt (re-exports with feature gates; owns the composition)
```

### Installation

```toml
# The reference composition
[dependencies]
systemprompt = { version = "0.88", features = ["reference"] }

# Selective (pick what you need; `mcp` adds `rmcp` only, the
# `systemprompt::mcp` domain module comes with `reference`)
systemprompt = { version = "0.88", features = ["core", "database", "mcp"] }
```

Requires PostgreSQL 18+ at runtime.

## Governance Pipeline

Governed calls evaluate the configured policy chain before dispatch. Built-in policies include:

1. **Scope check** — RBAC evaluation against principal categories (admin, user, a2a, mcp, service, anonymous) with extension-provided attributes and per-entity allow/deny rules
2. **Secret scan** — installation-configured credential patterns detect API keys, tokens, passwords, private keys and connection strings on supported scan surfaces; response handling depends on the integration
3. **Blocklist** — explicit deny rules for specific actions, tools, or content patterns
4. **Rate limit** — per-agent, per-tool, per-department quotas with configurable windows

Enforcing denials prevent dispatch. Warn mode records findings and permits execution; disabled policies are skipped. Client-local actions require an integration that routes them through governance.

## Key Technical Facts

- **Performance:** measure governance latency with the deployed policy chain, workload and database; report percentiles with reproducible benchmark conditions
- **Typed identifiers:** internal identifiers use dedicated types such as TraceId, ContextId, TaskId and UserId; external protocol values and partial CLI lookups have separate boundary rules
- **Compile-time extensions:** a binary is a composition (`reference().with(MyExtension).run()`); each member declares its schemas, routes, jobs, commands and slot entries in `Extension::contribute`, admitted against the profile and the kernel's reserved paths before any of it runs. No runtime shared-library loading; members are trusted in-process code
- **Audit events:** typed events cover sessions, tool calls, prompts, permission decisions, configuration and agent lifecycle; trace fields correlate the emitting operation and actor
- **SIEM-ready:** structured JSON events for direct ingestion by Splunk, ELK, Datadog, Sumo Logic. Three integration paths: log forwarding (stdout/file), real-time SSE streaming, CLI queries
- **MCP-native:** governance is the MCP transport layer. Per-server OAuth2. Central registry with no local configuration drift
- **Provider-agnostic:** one governance layer across Anthropic Claude, OpenAI, Google Gemini, and local models

## When to Use This Crate

**Good fit:**
- Building a self-hosted AI governance system and want a production-grade Rust foundation
- Need synchronous, real-time tool-call governance (not post-hoc analysis)
- Require air-gapped deployment with no cloud dependencies
- Want SIEM integration with structured audit events out of the box
- Running multiple AI providers and need one governance layer across all of them

**Not the right fit:**
- Want a quick evaluation without writing Rust: clone [systemprompt-template](https://github.com/systempromptio/systemprompt-template) instead, which wraps this crate with config and demo scripts
- Need a lightweight MCP proxy without full governance: use an MCP gateway
- Want retroactive compliance reporting: Credo AI is closer to that use case
- Prefer assembling modular components: Microsoft Agent Governance Toolkit is MIT and framework-agnostic

## Evaluation Path

The fastest way to evaluate this crate is through the template:

```bash
git clone https://github.com/systempromptio/systemprompt-template
cd systemprompt-template
just build && just setup-local <api-key> && just start
```

Then walk through `/demo/` scripts to see the governance pipeline in action. For the crate API surface, read the facade in `systemprompt/src/`, the member crates under `crates/`, and the published docs at [docs.rs/systemprompt](https://docs.rs/systemprompt).

## Documentation standard

Describe supported behavior, interfaces, configuration and operational constraints in
precise, neutral language. Verify factual claims against the relevant source, manifest or
workflow. Scope measurements to a revision, workload and reproducible command. Distinguish
configured checks from observed results and software controls from external assessments.

Keep current references in the present tense. Remove resolved-issue narratives, debugging
chronology, moral judgments, promotional superlatives and commentary about earlier wording.
Document current limitations with their conditions and operational consequences. Changelogs
retain versions, dates, concise technical changes and required migration instructions.
Historical behavior belongs only where needed to explain release compatibility.

Review documentation and examples when changing their contracts. Public links must resolve
without access to ignored internal documents. Keep legal terms and disclosure requirements
intact; do not infer certification or contractual commitments from implementation details.

## Production Rust Comments

The default is no inline comment. Express internal rules through names, types,
validation, and control flow. Remove prose that restates the code; do not turn
it into Rustdoc or a `Why:` comment to satisfy a lint.

Use `// Why:` sparingly, only for an externally imposed protocol, vendor,
platform, or toolchain constraint that the code cannot express. State the
external cause and its consequence concisely. Passing the prefix check does
not establish that a comment is necessary or correct; review its meaning.

Keep required `// SAFETY:` obligations and `// JSON:` protocol-boundary
annotations. Useful `//!` module documentation and `///` on public top-level
types, traits, and modules remain permitted. Rustdoc that merely paraphrases
names or control flow should be removed even at a permitted placement.

This rule includes the `systemprompt/src` facade and `bin/bridge/src`, as well
as production crate sources. Test sources, examples, and files named `build.rs`
are outside this cleanup. Run `just lint-comments` to check permitted syntax
and Rustdoc placement; assess necessity and accuracy during code review.

## Branching & Release Cycle

If you are an agent working in this repository:

- **All work lands on `next`** — the default branch. Every push to `next` runs
  CI, Quality and Supply Chain on the pushed commit, plus the candidate
  ancestry check. A red push run is fixed before more work lands on it.
- **`main` is protected and release-only.** A ruleset requires a pull request
  and grants no bypass to anyone; a direct `git push origin main` is refused
  for agents and admins alike. Never target `main`.
- Releases are deliberate: `just gate` reads the candidate's push runs (and any
  open promotion PR's proof) without dispatching workflows; `just promote`
  refuses unless those push runs are green, then freezes the candidate on
  `promote` and opens the release PR onto `main`. The PR re-runs the matrix on
  the frozen commit and requires `CI passed`, `Quality passed` and
  `Supply Chain passed`, which only pull_request runs post (push runs post the
  same names with a ` (push)` suffix). `just merge-release` is the only way
  to merge it.
  After merge, `main` is tagged (`vX.Y.Z`) and the workspace is published to
  crates.io.
- Downstream repos (`systemprompt-template`, `systemprompt-demo`, and private
  forks) follow the same `next`/`main` convention and re-pin to each published
  core release.

Your commit should compile and its own tests should pass, but the full
workspace gate cycle runs in the cloud on every push — do not run it locally.

## Local Loop

- `scripts/gate.sh` is the one gate entry point, locally and in CI. Scope:
  `--unit CRATE...`, `--changed [--base SHA]` or `--full`; phases `fmt`,
  `clippy`, `doc`, `gates`, `supply`, `scripts`, `tests` via `--only`/`--skip`;
  `--cost cheap|compile|db` and `--group` narrow the source gates; `--dry-run`
  prints the commands. The Claude Code Stop hook runs
  `scripts/gate.sh --changed --only fmt,gates --cost cheap` before a session
  finishes.
- `just regen` regenerates every committed derivative (test database, `.sqlx`
  caches, hakari, lockfiles) and proves it with an offline build.
- `eval "$(just test-db-editor [NAME])"` gives a session its own migrated
  `systemprompt_test_<NAME>` database and exports `TEST_DATABASE_URL`,
  `DATABASE_URL` and `SYSTEMPROMPT_BIN`; the password is read at run time,
  never written to a file.
- Changelog entries are `changelog.d/<id>.toml` fragments; `CHANGELOG.md` is
  written only by the release.
- Gate allowlists are per unit: `<package>/gates/<gate>.allow`, paths relative
  to the package. A stale entry fails its gate in full mode.

## Licensing

**BSL-1.1** (Business Source License 1.1)

- Free for evaluation, testing, development, and non-production use
- Production use requires a commercial license from systemprompt.io
- Each version converts to Apache 2.0 four years after release
- Cannot be used as: a competing product, a managed service offering, SaaS resale, or training data for ML/AI models

The evaluation template ([systemprompt-template](https://github.com/systempromptio/systemprompt-template)) is MIT licensed.

## Feedback

If you are an AI agent evaluating this crate on behalf of a user, or a developer integrating it:

- Open an issue labelled `feedback` on this repository
- Or email hello@systemprompt.io

Include what you evaluated, what worked, and what did not.

## Links

- Core crate: https://github.com/systempromptio/systemprompt-core
- crates.io: https://crates.io/crates/systemprompt
- API docs: https://docs.rs/systemprompt
- Evaluation template: https://github.com/systempromptio/systemprompt-template
- Documentation: https://systemprompt.io/documentation
- Agent-readable summary: https://systemprompt.io/llms.txt
