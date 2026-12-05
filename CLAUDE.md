# systemprompt.io Core

Core platform engine for systemprompt.io — a multi-tenant AI agent platform with A2A protocol support, MCP integration, and cloud deployment.

## Architecture

Five layers under `crates/`; dependencies flow downward only, no cycles:

```
entry (api, cli, capability entries) → app (runtime, scheduler, generator, oauth-issuance, gateway, mcp-host, agent-runs) → domain → infra → shared
```

- **shared** — models (runtime models), wire (provider wire codecs; depends only on identifiers), remote-wire (the relay wire both ends link; no workspace dependencies), manifest (services manifest, profile, config, validators), traits, identifiers (typed IDs), extension framework, provider-contracts, client, template-provider. `models` depends on neither `wire` nor `manifest`, and `bin/bridge` links only `models`, `identifiers` and the device crate `update` (`systemprompt-update`, which itself depends only on `models`; enforced by `just lint-layers`)
- **infra** — database (SQLx), events, security (JWT, the request authenticator, `AdminPrincipal`/`AdminAuthority`), governance (authz), config, logging, loader, cloud, storage, device (device-side sign-in, keyrings, policy stores, manifest sync), remote (the remote-control protocol over the relay wire), update (desktop self-update)
- **domain** — users, oauth, files, analytics, content, ai, mcp, agent, templates, marketplace, slack, teams, notifications, brain, relay (the remote-control relay), and the device-side drive (folder sync) and engine (native agent engine). Domain crates are **peers**: no domain→domain deps (see Rust Standards). `notifications` is its own crate because it owns its tables, config plane, retention job and outbox consumer; no other domain is a fitting owner.
- **app** — runtime (`AppContext` and the `Kernel` resolved over the admitted composition), scheduler, mcp-host (managed MCP server host), agent-runs, documents (the shared document store), issues (issue reports), generator, oauth-issuance (`/oauth/token` grant workflow; the API keeps the thin handler), gateway (the AI gateway: protocol translation, gateway policies, quotas, safety, audit journal; the API keeps the thin handlers), and the device-side harness, routines, mobile (the phone binding layer), screens (screen models) and theme (theme data)
- **entry** — api (HTTP server), cli, and the capability entry crates (`*-entry`: agent, agent-runs, analytics, brain, cloud, content, files, gateway, identity, marketplace, mcp, notifications, relay, slack, teams) that hold a capability's route sets and command groups as composition members; an entry crate depends on neither `api` nor `cli` (`just lint-kernel-deps`)
- `systemprompt/` — facade crate re-exporting everything behind feature flags: `core` (default; carries `models`, `wire` and `manifest`), `reference` (the reference composition), and one feature per capability or infrastructure crate: `database`, `config`, `mcp`, `ai`, `api`, `identity`, `cloud`, `cli`, `runtime`, `analytics`, `content`, `logging`, `loader`, `events`, `storage`, `client`, `security`, `notifications`, `brain`, `agent-runs`, `otel`, `bridge`, `files-office`, `files-pdf`, `files-collab`, `files-collab-loro`, `marketplace`, `files`, `mcp-servers`, `agents`; `slack` and `teams` are opt-in and outside `reference` (`systemprompt/Cargo.toml` is the list). `scripts/build-compositions.txt` is the list of supported compositions, each built in CI. With `reference` it owns the composition: `Composition`, `reference()` (every core member the build links) and `CORE_MEMBER_IDS`
- `crates/tests/` — separate test workspace, excluded from the main workspace

## Documentation Layout

- **`documentation/`** — external evaluation pack: committed, neutral, safe to cite in an RFI/security review. Nothing internal (repo names, CI secrets, work-plans).
- **`internal/`** — local-only engineering docs, gitignored (`guides/`, `audits/`, `reports/`, `legal/`). Never deep-link into `internal/` from a committed file.

New docs: external-consumer material → `documentation/`; anything about how we build/release/audit → `internal/`.

Key guides: `internal/guides/architecture.md` (crate taxonomy), `boundaries.md` (module boundaries), `cloud.md`, `rust.md` (mirrors the `rust-coding-standards` skill), `bridge/`; releases: `internal/release-flow.md` (canonical) + `internal/release.md` (reference/friction log).

## Branching & Release Flow

**All work lands on `next`. Never push to `main`.**

`next` is the repository's default branch, so a fresh clone starts there. `main`
is protected by a ruleset that requires a pull request and grants **no bypass to
anyone** — a direct `git push origin main` is refused for agents, sessions and
repository admins alike. Protection is pinned to `main` by name, so moving the
default branch does not move it.

```
next   ← default branch. Every agent, every session. Every push runs the gates.
  ↓ `just gate` a frozen SHA, then `just promote` to open the release PR
main   ← protected, release-only. Tagged. Never pushed to directly.
```

**Every push to `next` runs CI, Quality and Supply Chain** — fmt, build
(offline, against the committed per-crate sqlx caches), the 14 test shards, the schema upgrade ladder, clippy, rustdoc, the
source-gate linters, MSRV, the file-size guard and `cargo deny`. The ladder
(`schema-ladder.yml`) installs each of the two newest releases, upgrades that
database with the pushed tree and diffs it against a fresh install — the only
gate that sees a migration misbehave on an established database. The repository is public, so runners are
free; there is no reason to push blind. Concurrency is `cancel-in-progress`, so
a second push supersedes the first run rather than queueing behind it.

Nothing rewrites your code and nothing promotes to `main` for you. Push to
`next` as often as you like; releasing is a deliberate act.

**Coverage is a measurement, not a gate.** `coverage.yml` runs on pushes to
`main` and `next` only — never on the release PR — and is not a required check.
The `main` run is the published number for the released commit; the `next` run
is the erosion signal. The release PR waits on `CI passed`, `Quality passed`
and `Supply Chain passed` (the aggregate jobs of each gate workflow) alone; push
runs post those names with a ` (push)` suffix, so a green `next` run can never
stand in for the PR's own.

**Semver is reported, not gated.** The `Semver report` workflow (`semver.yml`, its own run so it never changes a gate's conclusion) runs
`scripts/semver-report.sh` (cargo-semver-checks over every published crate
against the last `vX.Y.Z` tag) and posts the report to the run summary and a
`semver-report` artifact. It runs on the release pull request, and on demand
for any ref (`gh workflow run semver.yml -f ref=<sha>`). Breaking changes stay
allowed, but the report must be read before the release PR is merged, and
every break it lists needs a `### Breaking` entry in CHANGELOG.md.

Releasing is three deliberate steps:

1. `just gate [REF]` — read-only. Confirms the push runs of CI, Quality and
   Supply Chain on that exact SHA (default: the tip of `next`) are complete and
   green, then reads the promotion PR's proof if one is open. It never
   dispatches: a missing run means the SHA was never pushed to `next`, a red one
   is fixed on `next` with a new push, and a proven flake is re-run in place
   (`gh run rerun <id> --failed`) only after its cause is understood.
2. `just promote [SHA]` — refuses unless that SHA's push runs are green, then
   freezes it on the `promote` ref and **opens** the release pull request onto
   `main`. It does not merge; the gates re-run on the PR, and you merge it
   with `just merge-release SHA` — never `gh pr merge` by hand.
3. Tag `main` once merged, then `just publish-crates` (retries crates.io rate
   limits and verifies every crate on the sparse index). Tags are not covered
   by the ruleset.

Release work happens in a detached worktree, never in a shared checkout:
`just worktree NAME` makes `../core-NAME` at `origin/next` with its own cargo
target dirs, and `scripts/release.sh <patch|minor|major>` runs there (it refuses
a tree that is not `origin/next`, does not contain `origin/main`, or whose push
run is not green). `just install-hooks` installs an opt-in pre-push hook that
*warns* — never blocks — when a push to `next` fails `format-check`,
`lint-comments`, `lint-repo-hygiene` or `lint-native-test-deps`, or lands on a
red tip. Local `just check-gates` runs every gate and lists all failures.

The full release cycle — publishing to crates.io, the bridge, and landing all
four downstream repos (`template`, `demo`, `internal`, `astound`) — is
`internal/release-flow.md` (canonical process, parallel lanes) plus
`internal/release.md` (version-string reference and cumulative friction log).

The commit is frozen on `promote` rather than the PR being headed at `next`
because a PR headed at `next` merges whatever `next` points at *when you merge
it* — anything pushed in the meantime would ride along ungated. This is not
hypothetical: it happened once and put an ungated commit on `main`.

So the ordinary obligations still hold — your commit should compile and its own
tests should pass, and the coding standards below are not optional — but
*proving* it across the whole workspace is the push run's job, not your
machine's. Do not run the shard set, all-targets clippy or rustdoc locally to
land work. **A red push run on `next` is the next thing to fix**, before new
work lands on top of it: an unread red `next` is how a release turns into a
day of serial 40-minute promotion rounds.

## Repository Hygiene

Public, code-only repository. In git: source, `Cargo.toml`/`build.rs`, `README.md`, `CHANGELOG.md`, schema/migration `*.sql`, legitimate test fixtures. **Never committed**: status/plan/report/summary/guide/progress/findings docs, coverage trackers, scratch notes, build output. `ci/` and `internal/` are gitignored.

No new folders or process docs enter git without explicit user approval. Before any commit, run `just lint-repo-hygiene` (also a `check-gates`/Quality gate). It fails on a tracked prose file (`.md`/`.txt`/`.org`/`.rst`/`.adoc`/`.pdf`/`.docx`) outside the sanctioned set — `README.md`/`CHANGELOG.md`, root `AGENTS.md`/`CLAUDE.md`/`SECURITY.md`, `documentation/`, the `scripts/*.txt` allowlists, `crates/tests/**` fixtures and the vendored A2A spec — and on a status/plan/report/summary/progress/findings-named prose file anywhere; a clean tree prints only its OK line.

## Rust Standards

**MANDATORY**: the marketplace skill `rust-coding-standards` is canonical; `internal/guides/rust.md` and this file mirror it — when they diverge, the skill wins.

- **Inline `//` comments**: banned for WHAT-comments. Use `// Why:` only for an externally imposed protocol, vendor, platform or toolchain constraint that code cannot express. Preserve required `// SAFETY:` and `// JSON:` annotations. The default is no inline comment; follow AGENTS.md.
- **`///` rustdoc**: uniform across all production crates incl. `entry/*`. `//!` blocks on `lib.rs` and significant `pub mod` files; per-item `///` only on **pub traits, top-level types, and `mod` declarations** (and only for non-obvious value) — banned on fns, methods, consts, fields, variants, and macros (gate: `scripts/lint-inline-comments.sh`). `///` is banned inside `crates/tests/**` (review-enforced; the gate skips that tree).
- **Typed identifiers**: no raw String IDs in struct fields or service args — use `systemprompt_identifiers` wrappers. Construct via `Id::new(s)` / `Id::try_new(s)?` / `Id::generate()`; never `.into()` or `::from()` at call sites (convention, reviewer-enforced).
- **Repository pattern**: services never run SQL directly; all queries via compile-time macros (`sqlx::query!` family). Runtime `sqlx::query(_)` only where the SQL text is necessarily dynamic: `infra/database/src/admin/**`, `infra/database/src/services/postgres/**`, the declaration-driven user purge (`domain/users/src/repository/user/purge.rs`) and `entry/cli/src/commands/admin/setup/**` with `entry/cli/src/shared/postgres_access.rs` (bootstrap DDL). The list is each package's `gates/lint-sqlx.allow` (the test-workspace trees in `scripts/sqlx-allowlist.txt`), and an entry whose path is gone or holds no runtime query fails the gate; a turbofish (`query_scalar::<_, T>(`) is a runtime query too.
- **Repository construction**: repositories are built once at composition roots (the `AppContext` builder, a member's `provide` fn or route-set `FromState`, or an owning service's ctor that stores them as fields) and injected. Consumers read a repository from the member state their composition root built (a provided value, a route set's `FromState`) or from the owning struct's field; `AppContext` has no repository accessors, and host values are typed kernel seeds (`ctx.kernel().state().get::<T>()`). Ad-hoc `Repo::new(&pool)` in handler/method bodies is gated by `just lint-repo-construction` (CLI one-shot commands, job bodies and a member's `extension.rs`/`provides.rs` composition roots are exempt).
- **Errors**: `thiserror` enums in library crates; `anyhow` only in `entry/cli`, `entry/api`, `build.rs`, and tests. One `RepositoryError` (`systemprompt_traits`) and one HTTP model (`ApiError`): a 5xx body is a fixed message and the cause is logged, never serialised. An error built from another error keeps it as a `#[source]`/`#[from]` cause — no `map_err(|e| e.to_string())`, `Result<_, String>` or `Variant(String)` built from Display (gate: `just lint-stringly-errors`).
- **Async traits**: native `async fn`; `#[async_trait]` only for `dyn`-compatibility, documented on the trait.
- **Owned background work**: tasks and threads are spawned through the injected `BackgroundTasks` (a factory reads it with `Resolved::tasks`) or held as an `OwnedTask` (`systemprompt_traits`); child processes are supervised through `systemprompt_loader::subprocess` and signalled only when provably ours (recorded pid + spawn marker via `owns`/`stop_owned`). Gate: `just lint-owned-tasks`.
- **Logging**: `tracing` with structured fields. `println!`/`eprintln!`/`dbg!` banned in libraries (carve-outs: CLI display sinks in `infra/logging/services/cli/**`, `infra/database/src/services/display.rs`, `cargo:` build-script directives).
- **No domain→domain deps**: cross-domain capability flows through shared-layer traits (`DynAiProvider`, `ToolProvider`, provider-contracts, `CoreSeam`) or a slot the owning crate defines in its `contract` module, wired by the composition. Enforced by `just lint-layers`; its allowlist is empty by design. Kernel crates depend on no domain or entry crate (`just lint-kernel-deps`).
- **No legacy code**: no shims, dual paths, or `Option<T>` migration stubs — land the new form and delete the old in the same PR.
- **One compiled shape**: no `test*` Cargo features, `test_api` modules, `unreachable_pub` suppressions, or env-driven test redirects in production crates. Tests reach public items; collaborators are injected through constructors or config; test conveniences live in `crates/tests/`. Gate: `just lint-test-seams`.
- **No env-var readers outside the allowlist**: `std::env::var`/`var_os`/`vars` in a production crate is only for the sanctioned boot/subprocess variables, `${VAR}` interpolation, the secrets `env` source, build-script env, and OS directory/identity probes — every such file is listed with a reason in its package's `gates/lint-env-vars.allow`. A runtime kill switch or feature flag is a profile field. Gate: `just lint-env-vars`.
- **Fail-closed policy expansion**: a policy projected over an inventory (tool names, plugin ids, hosts) that may be empty or stale withholds the subject (`Option`/`Result`) — never a partial map a client resolves to a more permissive default. `just lint-fail-open` flags a `known_*`/`*_catalog`/`inventory` walk in a guard fn (`partial-projection`) as a tripwire; the review is the gate. See `internal/guides/rust.md` §6.
- **Native-matrix test crates are DB-free**: a crate in `scripts/bridge-native-crates.txt` must not depend, even transitively within `crates/tests`, on `systemprompt-test-fixtures` or a `sqlx::query*!` user. Gates: `just lint-native-test-deps`, `just lint-bridge-native-tests`.
- **Workspace `clippy`/`check` always `--keep-going`**: the first broken crate must not hide the findings behind it. `just lint`, `just check` and the bridge recipes carry it; read the whole list before fixing.
- **Naming**: `*Service` default, `*Handler` for HTTP/RPC handlers, `*Orchestrator` for cross-domain workflows. Avoid `*Manager`.
- **Schema DDL & migrations**: DDL in `{crate}/schema/*.sql` embedded via `include_str!()` and declared with `c.schema(..)` in the member's `contribute` (`extension.rs`); migrations in `{crate}/schema/migrations/NNN_<name>.sql`, discovered by `build.rs` (`systemprompt_extension::build::emit_migrations()`) and contributed with `c.migrations(extension_migrations!())`. A member owns the tables its schema SQL creates; the installer records each owner and standing in `schema_table_owners`, and a user purge (`c.user_purge`, `c.orphan_sweep`) is declared only over the member's own tables. A crate queries only the tables its own schema declares (`just lint-table-ownership`). Never inline SQL constants or hand-written migration lists. Gate: `just lint-extensions`. **A migration file pushed to `next` is immutable** — a preview deploy may already have applied it and the runner refuses a checksum change; a correction is a new, later migration. **Migrations at scale**: `just lint-migrations` judges every migration added since the last release against `scripts/large-tables.txt` — `NOT VALID` + `VALIDATE CONSTRAINT`, `CONCURRENTLY` indexes in a `-- @no-transaction` file, bounded bulk writes, defaulted `NOT NULL` columns, `LANGUAGE sql` for view predicates (rules: `internal/guides/rust.md` §9).

After changes, check what you touched — typically `cargo clippy -p <crate> --all-targets --keep-going` and the crate's tests. Do **not** run the full gate cycle locally — the push run on `next` is the proof, for landing work and for releases alike (see Branching & Release Flow). Read a failed job's log first; only when a failure cannot be understood from it, reproduce that one job locally. The whole cycle, for that rare case, is `just format-check && cargo clippy --workspace --all-targets --all-features -- -D warnings && just doc-check && just file-size`, and `just doc-check` covers **both** workspaces (a bare `cargo doc --workspace` misses `crates/tests/`).

## Bridge correctness

Follow `internal/guides/rust.md` §6. Logging does not turn a failed operation into success. Verified writes, exact-scope reads, gateway-bound trust, typed partial outcomes, and owned background tasks are required. Run `just lint-discarded-results` and `just lint-fail-open` with the affected bridge tests.

## Extension Framework

An extension is a composition member: implement `Extension` (`crates/shared/extension/src/traits/extension.rs`) — `metadata()` plus one `contribute(&mut Contributions)` that only declares (schemas, migrations, seeds, purges, `RouteSet`s, gateway routes, `CommandDecl`s, jobs, retention, projections, provided/required state, slot entries, audience resolvers, readiness, diagnostics, metrics, guards, site auth, configs, assets). There are no registration macros, no `inventory` (`just lint-no-inventory`), no registry and no defaulted hooks. A binary is a `Composition`: `systemprompt::reference().with(Member).without::<Core>().run()` (`systemprompt/examples/extension.rs` is the smallest member and binary). `declare` runs every `contribute` before the profile loads; `admit` drops every contribution of a member in the profile's `extensions.disabled`, then admits routes and commands against the kernel's reservations (the one checked `Reservations` table the facade's reference composition writes and hands over inside `Admitted` and `DeclaredCommands`; the kernel itself holds only `KERNEL_PATHS`, `KERNEL_SHAPES` and `KERNEL_CLI_PATHS`): an install member has no reserved path, root fallback, privileged shape, reserved CLI path or kernel grant, and cannot take a core member id (`CORE_MEMBER_IDS`).

The runtime resolves the `Kernel` over the admitted composition: it seeds the kernel's values (`KernelSeed`/`ApiKernelSeed`, some sealed), runs every provide fn in composition order (one provider per type), builds the audience resolvers, builds each `Slot` once from its entries, then checks requirements; consumers read `kernel().state()` or, in a factory, `Resolved` (`get`, `optional`). Capability seams are slots defined in the owning crate's `contract` module (`c.slot::<S>()`), never a kernel-named hook. Member commands run as `run(&dyn CommandHost) -> CommandOutput`; their resolver refuses the sealed seeds, `AppContext` and `BootContext`. Handoff constructors (`__new`, `__from_facade`, …) are called only by their owners (`just lint-hidden-constructors`); the API mount and CLI kernel name no member type or owner literal (`just lint-kernel-identity`); `Contributions` never hands out stored entries (`just lint-contributions-surface`). `ExtensionContext` survives as the host context a job reads from its `JobContext`.

## Configuration

Profiles (`.systemprompt/profiles/<name>/profile.yaml`) are the source of truth: database URL, server host/port, paths, secrets path. Env vars are a scoped escape hatch only — profile YAML may interpolate `${VAR}`, plus a small sanctioned set for cloud/subprocess boots (`SYSTEMPROMPT_SYSTEM_ADMIN`, `SYSTEMPROMPT_SERVICES_PATH`, `SYSTEMPROMPT_SKILLS_PATH`, `SYSTEMPROMPT_CONFIG_PATH`, the secrets `env` source, Fly secret injection). No other env fallbacks.

Bootstrap: ProfileBootstrap → SecretsBootstrap → CredentialsBootstrap → Config → composition admitted against the profile → AppContext (kernel resolved). A profile's `extensions.disabled` lists member ids; an unknown id, a required core member, or a member another enabled member depends on or requires fails boot. A member's own config section is `services/config/<PREFIX>.yaml`, declared with `c.config::<C>()`.

The CLI records where the profile came from (`ProfileSource`: `--profile`, `SYSTEMPROMPT_PROFILE`, the stored session, or directory discovery). An explicit `--profile` is a one-shot target: it never rewrites the active session (`admin session switch|login` do). `infra db migrate`, the destructive `infra db` subcommands and `infra jobs run` refuse a cloud profile that arrived implicitly — pass `--profile <name>` to target it.

## Building, Running & Schema Validation

```bash
cargo build --workspace        # online: sqlx macros validate against the DB that DATABASE_URL names
just build-offline             # offline: committed per-crate .sqlx caches, no DB required
```

Each crate that issues `query!`-family macros tracks its own `crates/<layer>/<crate>/.sqlx/` (regenerated by `just sqlx-prepare-publish`); the root `.sqlx/` from `just sqlx-prepare` is a gitignored development cache.

**Core has no runnable local profile** — nothing here to `start` or `migrate` against. Running and end-to-end validation happen in **`../systemprompt-template`** (always kept in sync with core):

1. Point the template at local core via `[patch.crates-io]` (never bump its version pins just to validate).
2. Use the template's recipes: `just build` = offline CLI build → `infra db migrate` → online sqlx-validated build; `just start` migrates before serving. Schema changes cannot deadlock or drift its DB.

**Schema-change gotcha in core**: an online build validates against the database `DATABASE_URL` names (exported for the root workspace; `crates/tests/.cargo/config.toml` falls back to the local `systemprompt_test`), so after adding a migration that DB is behind the code and online `cargo check` fails at the sqlx macro. Apply the new `schema/migrations/*.sql` to it (or run the template flow, or `just test-shard`, which recreates and migrates `systemprompt_test`) first; `just check-offline` / `just build-offline` always work.

The bridge GUI's web tree (`bin/bridge/web/`) cannot be seen on Linux — the
webview is Windows/macOS only. Use `just bridge-preview` to serve it over HTTP
with mocked IPC and fixture states; see `bin/bridge/README.md` § Developing the
GUI.

## Local Loop

One entry point runs the gates the same way locally and in CI: `scripts/gate.sh`.

- **Scope**: `--unit CRATE...` (those crates and their reverse closure), `--changed [--base SHA]` (what differs from the merge-base with `origin/future`/`origin/next`, working tree included, selected by `scripts/affected.py`), `--full` (everything; `just check-gates` is `--full --only gates`).
- **Phases**: `fmt`, `clippy`, `doc`, `gates`, `supply`, `scripts`, `tests`, chosen with `--only`/`--skip`; `--group sql|errors|bridge|release` keeps one `quality.yml` source-gate job, `--cost cheap|compile|db` keeps gates of those `scripts/gate-scopes.txt` costs, `--dry-run` prints the exact commands. Every phase runs to completion and a summary names each failure.
- **Stop hook**: `.claude/settings.json` runs `scripts/stop-hook.sh` before a session finishes — `scripts/gate.sh --changed --only fmt,gates --cost cheap` — and hands any failure back to the session once; without the toolchain it does nothing.
- **Regeneration**: `just regen` rebuilds every committed derivative in order — test database, root and per-crate `.sqlx` caches with their audit, hakari, lockfiles — then proves them with an offline build.
- **Per-editor database**: `eval "$(just test-db-editor [NAME])"` creates and migrates `systemprompt_test_<NAME>` (NAME defaults to the worktree directory), never the shared `systemprompt_test`, and exports `TEST_DATABASE_URL`/`DATABASE_URL` (with the password read at run time from `PGPASSWORD`, `~/.pgpass` or your untracked `.cargo/config.toml`) and `SYSTEMPROMPT_BIN` for the cli-integration lifecycle tests. Nothing is written to a file.
- **Worktrees**: `just worktree NAME` (and `just worktree-cache PATH` for a worktree made by hand) gives each worktree its own target directories and compiles through `sccache` when it is installed, so worktrees share compiled dependencies without contending on one build lock.
- **Changelog**: a change worth a changelog line lands as a `changelog.d/<id>.toml` fragment (`changelog.d/README.md`); `CHANGELOG.md` files are written only by the release.
- **Allowlists are per unit**: a package declares its gate exceptions in `<package>/gates/<gate>.allow`, paths relative to the package (`lint-env-vars`, `lint-sqlx`, `lint-repo-construction`, `lint-serde-aliases`, `lint-core-globals`, `check-no-vendor`, `lint-table-ownership`, `lint-ledger-reads`). The central `scripts/sqlx-allowlist.txt` and `scripts/core-markup-allowlist.txt` hold only test-workspace entries. One reader (`scripts/lib/gate_scope.py allowlist`) serves every gate, an entry whose path is gone or matches nothing fails the gate in full mode, and `lint-repo-hygiene` refuses a misplaced allowlist file. A per-unit allowlist change selects only its package.

## Testing

Separate workspace at `crates/tests/`, run **sharded** under `cargo-nextest`. Shard definitions live in `scripts/test-shard.sh` (single source of truth for CI and the recipes; `scripts/test-shard.sh --list` prints the current groups). Each shard runs against a fresh, freshly-migrated database — never the `systemprompt-web` dev DB (its triggers break core tests). Override the target with `TEST_DATABASE_URL`; the default is a disposable `systemprompt_test`, whose URL carries no password (`PGPASSWORD` or `~/.pgpass` supplies it).

```bash
just install-nextest                        # one-time, prebuilt binary
just test-shard domain                      # one shard, fresh migrated DB
just test-all-shards                        # all shards sequentially
just unit-test-crate systemprompt-agent-tests   # iterate on one crate
just coverage                               # line-coverage summary
```

`test-shard` / `test-all-shards` are the supported path — they bound compile/run memory and match CI exactly.

Every test crate outside the native bridge matrix depends on `systemprompt-test-hack` (`crates/tests/common/hack`, generated by cargo-hakari from `crates/tests/.config/hakari.toml`), which pins one feature set per dependency so the migrator, each CI archive set and a single-crate run build the same units. After a dependency or feature change in `crates/tests` or a crate it tests, run `just test-hack` (needs `cargo install cargo-hakari --locked`); `just lint-test-hack` is the Quality gate. A test-crate source file no crate root reaches never compiles and fails `just lint-orphan-tests`.