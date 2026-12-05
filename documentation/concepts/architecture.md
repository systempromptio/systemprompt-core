# Architecture

How systemprompt-core is organised into layers, how a request flows through them, and how the runtime container is assembled at startup.

The root workspace contains 71 members, including the `systemprompt` facade. Production crates are arranged into five layers; the device-side crates (device, remote, update, drive, engine, harness, routines, mobile, screens, theme) are listed in the layer directory they live in but are composed into the binary on a user's machine or phone, never into an instance. `Cargo.toml` defines workspace membership; `scripts/lint-layers.sh` checks dependency boundaries. The bridge and tests use separate workspaces.

## The five layers

Dependencies flow in one direction only — downward. A crate may depend on crates in its own layer or any layer below it, never above.

```
┌─────────────────────────────────────────────┐
│  FACADE   systemprompt                        │  re-exports, feature-gated
└───────────────────┬───────────────────────────┘
                    │
┌───────────────────▼───────────────────────────┐
│  ENTRY    api, cli, capability entries         │  wiring, no business logic
└───────────────────┬───────────────────────────┘
                    │
┌───────────────────▼───────────────────────────┐
│  APP      runtime, scheduler, generator,       │  cross-domain orchestration
│           oauth-issuance, gateway, mcp-host,   │
│           agent-runs, documents, issues        │
└───────────────────┬───────────────────────────┘
                    │
┌───────────────────▼───────────────────────────┐
│  DOMAIN   users oauth files analytics content  │  bounded contexts (SQL + repos
│           ai mcp agent templates marketplace   │  + services), no cross-domain deps
│           notifications brain relay            │
└───────────────────┬───────────────────────────┘
                    │
┌───────────────────▼───────────────────────────┐
│  INFRA    database events security config      │  stateless cross-cutting utilities
│           governance logging loader cloud       │
│           storage                              │
└───────────────────┬───────────────────────────┘
                    │
┌───────────────────▼───────────────────────────┐
│  SHARED   models wire manifest traits          │  types and shared contracts
│           identifiers extension client         │
│           provider-contracts template-provider │
│           remote-wire                          │
└─────────────────────────────────────────────────┘
```

| Layer | What it contains | What it may depend on |
|-------|------------------|-----------------------|
| Shared | Shared types, traits, identifiers, clients and integration primitives. | Other shared crates only |
| Infra | Stateless cross-cutting utilities (connection pooling, JWT validation, config loading, tracing, the event bus). I/O is allowed; persistent domain state is not. | Shared |
| Domain | Bounded contexts. Each owns its database tables, repositories (`src/repository/`), and services (`src/services/`). | Shared, Infra |
| App | Orchestration of multiple domains for workflows. No business logic of its own. | Shared, Infra, Domain |
| Entry | Binaries and the HTTP surface. Pure wiring. | All layers |
| Facade | `systemprompt`: feature-gated re-exports for external consumers on crates.io. | All layers |

### Why domains do not depend on each other

Domain crates do not depend on other domain crates. A capability one domain needs from another is reached in one of two ways:

- A trait defined in `shared/traits` (or `shared/provider-contracts`), implemented by the providing domain and consumed as `Arc<dyn Trait>` by the dependent one.
- An event published through `infra/events` and observed by a subscriber.

Cross-domain orchestration that would otherwise create a domain-to-domain edge is lifted up a layer. The runtime, scheduler, generator and gateway compose domain services through their dependencies and extension contracts. The wiring of all domains together happens in `entry/api`.

Analytics follows the same ownership rule for database access. Users owns session
persistence, logging owns analytics-event persistence, and content provides
authoritative catalog counts through shared traits. Behavioral decisions use
those primary owner interfaces. Reports read analytics-owned `report_*` views
over the owners' source tables; see
[analytics ownership and reporting](analytics-migration.md).

This is why the extension framework matters to the layering (see [extensions.md](extensions.md)): a capability is a slot its owning crate defines and other members contribute to, wired at the composition root rather than through compile-time dependency edges, so a domain never needs to name another domain to reach it.

## Request data flow

An inbound HTTP request is handled entirely in the entry layer's middleware and route stack, calling down into domain services through the shared `AppContext`. The ordering below is the path through `entry/api`; the authorization controls are described in [authentication.md](authentication.md).

```
HTTP request
   │
   ▼
client-IP resolution        (trusted-proxy gated; feeds rate-limit / IP-ban / bot controls)
   │
   ▼
rate limit · IP ban · bot checks
   │
   ▼
JWT extraction + validation  (kid, alg bound to its key: EdDSA/RS256, exp/nbf/iat, act-chain cap)
   │
   ▼
authorization hook           (fail-closed default-deny; webhook / disabled / unrestricted modes)
   │
   ▼
route handler                (calls a domain service via AppContext)
   │
   ▼
domain service ── repository ── database (compile-time-checked SQL)
   │
   ▼
response  (+ x-trace-id echoed; access logged to the logs table and to tracing)
```

Every layer in this path obtains the resources it needs from the kernel the composition resolved, reached through the shared `AppContext`.

## AppContext and the bootstrap order

`AppContext` (`crates/app/runtime/src/context/`) holds two things: the admitted composition and the `Kernel` resolved over it. Its public surface is its constructors (`builder`, `new`, `from_parts`) and the two readers `kernel()` and `admitted()`. Every host value (the configuration, database pool, paths, signing keys, service registry, shutdown request and the rest) is a typed kernel seed read with `ctx.kernel().state().get::<T>()`; a missing seed is a typed `RuntimeError::Missing`, never a default. The values the context builds itself are sealed into the kernel state, so no member's route state, job or command resolves them. Cloning the context is two reference-count bumps; the HTTP server, the scheduler and CLI commands clone it into handlers, jobs and spawned tasks.

A member's own state reaches it through what it declared in `contribute`: provided values, typed slots and route-set state, resolved by the kernel. An optional value a member reads (`Resolved::optional`) is absent when its provider is disabled or not admitted, and the reader degrades rather than assume presence.

The context is assembled by `AppContextBuilder::build` (`crates/app/runtime/src/builder/`), which owns a fixed bootstrap order. The configuration half of that order runs earlier, in `infra/config`:

```
ProfileBootstrap  →  SecretsBootstrap  →  CredentialsBootstrap  →  Config  →  AppContext
```

1. **ProfileBootstrap** loads the active `profile.yaml`. Profiles are the single source of truth for configuration; there are no environment-variable fallbacks for profile values (`${VAR}` interpolation inside profile values is supported). See [the configuration guide](../guides/configure.md).
2. **SecretsBootstrap** loads the secrets envelope. The envelope is customer-owned; the binary never holds the master key.
3. **CredentialsBootstrap** loads cloud credentials where present.
4. **Config** builds the validated configuration object and confirms required paths exist.
5. **Composition** is admitted against the profile: every contribution of a disabled member is dropped, and routes, commands and providers are checked against the kernel's reservations.
6. **AppContext** is assembled from the admitted composition. Within `AppContextBuilder::build` the steps run in order: core layer (profile, app paths, files config, database pool) → schema installation over the admitted members → content configuration and geolocation → seeded repositories → identity (user service, system admin, MCP registry) → AI service → event routing → kernel state seeded and the kernel resolved (provide fns, audience resolvers, slots, requirements) → authorization stage (subject providers, authz hooks, marketplace seams) → governance → domain repositories.

A failure at any step propagates as a `RuntimeError` and aborts startup. Configuration and schema validation are blocking by design — there is no `--force` bypass.

### Shutdown

The API handles Ctrl-C and, on Unix, SIGTERM. It signals shutdown readiness at once, keeps accepting for the profile's `server.shutdown.pre_stop_delay_secs`, then drains connections for `drain_grace_secs`, extended to `longest_stream_secs` (600 s by default) while a response stream is open. Teardown then stops the scheduler, terminates registered child processes (`child_grace_secs`) and drains owned background work, including a final gateway journal settlement (`background_grace_secs`), under a separate `forced_exit_grace_secs` deadline. A second shutdown signal exits immediately. Long-lived connections can be interrupted when the drain deadline expires. See `crates/entry/api/src/services/server/shutdown.rs`.

## See also

- [extensions.md](extensions.md) — how compile-time extensions plug capabilities into this graph without creating cross-crate edges.
- [authentication.md](authentication.md) — the authentication and authorization controls in the request path.
- [The deployment reference architecture](../guides/deploy-production.md) — how the layers map onto a deployed topology.
