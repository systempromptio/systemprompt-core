# systemprompt.io OS - Lean Justfile
# Use CLI directly with global flags: --json, --verbose, --debug, --no-color

# The pinned nightly runs rustfmt only (rustfmt.toml uses unstable options);
# every compile, lint, test and release runs on rust-toolchain.toml's stable.
NIGHTLY := "nightly-2026-06-03"

# Show all commands
default:
    @just --list

# =============================================================================
# BUILD & TEST
# =============================================================================

# Lint: typed identifiers. Names derive from crates/shared/identifiers; fields
# and fn arguments typed String/&str/Uuid fail unless listed as boundary values.
lint-raw-ids *ARGS:
    ./scripts/lint-raw-ids.sh {{ARGS}}

# Per-crate and per-name counts for lint-raw-ids (always exits 0).
lint-raw-ids-report:
    ./scripts/lint-raw-ids.sh --report

# Security-critical lookups read the primary, never a lagging replica.
lint-authoritative-reads *ARGS:
    ./scripts/lint-authoritative-reads.sh {{ARGS}}

# Build workspace
build:
    cargo build --workspace

# Build workspace offline (uses cached .sqlx metadata, no database required)
build-offline:
    SQLX_OFFLINE=true cargo build --workspace

# Build CLI only
cli:
    cargo build -p systemprompt --bin systemprompt --features reference

# Build CLI offline (uses cached .sqlx metadata, no database required)
cli-offline:
    SQLX_OFFLINE=true cargo build -p systemprompt --bin systemprompt --features reference

# Build the Bridge helper + sync agent (credential helper, plugin/MCP sync)
build-bridge TARGET="":
    #!/usr/bin/env bash
    set -e
    if [ -n "{{TARGET}}" ]; then
        cargo build --manifest-path bin/bridge/Cargo.toml --release --target {{TARGET}}
    else
        cargo build --manifest-path bin/bridge/Cargo.toml --release
    fi

# Serve the bridge GUI's web tree over HTTP so a browser can render it.
#
# The desktop webview is Windows/macOS only and reads its assets over a wry
# custom protocol, so this is the only way to see the GUI on Linux. Assets come
# off disk: edit CSS/JS/HTML and refresh, no rebuild between edits. Drive it
# with ?fixture=<name> — see bin/bridge/web/dev/fixtures and
# bin/bridge/README.md § Developing the GUI.
bridge-preview PORT="4310":
    cargo run --manifest-path bin/bridge/Cargo.toml --features dev-preview \
        --bin systemprompt-bridge -- dev-web --port {{PORT}}

# Build systemprompt-bridge for all supported release targets
build-bridge-all:
    just build-bridge aarch64-apple-darwin
    just build-bridge x86_64-apple-darwin
    just build-bridge x86_64-pc-windows-msvc
    just build-bridge x86_64-unknown-linux-gnu

# Wrap the bridge binary in a macOS .app bundle (Info.plist + AppIcon.icns)
bundle-bridge-mac TARGET="":
    #!/usr/bin/env bash
    set -e
    if [ -n "{{TARGET}}" ]; then
        just build-bridge {{TARGET}}
        bin/bridge/scripts/make-mac-app.sh --target {{TARGET}}
    else
        just build-bridge
        bin/bridge/scripts/make-mac-app.sh
    fi

# Prepare the workspace sqlx offline cache (development only; requires a
# running database). Deterministic: see scripts/sqlx-prepare.sh.
sqlx-prepare:
    scripts/sqlx-prepare.sh workspace

# Prepare per-crate SQLx caches for publishing (requires a running database).
#
# Each published crate ships its own `.sqlx/` so crates.io can build it offline.
# The crate set is derived from `cargo metadata` and narrowed to crates whose
# src/ invokes a `query!`-family macro; `entry/api` is excluded because it
# issues none. Every crate is cleaned before it is prepared so the
# result does not depend on target/ state, and a cache that shrinks is rejected
# unless PREPARE_ALLOW_PRUNE=1. `sqlx-verify-offline` is the correctness gate.
sqlx-prepare-publish:
    scripts/sqlx-prepare.sh publish

# Every per-crate .sqlx cache must hold only the queries its own src/ issues
# (ownership by SQL text). `sqlx-prepare-publish` prunes foreign entries as it
# goes; this is the read-only check, no database or rebuild needed.
sqlx-audit-caches *ARGS:
    scripts/sqlx-audit-caches.sh {{ARGS}}

# Verify every SQLx crate compiles against its own per-crate .sqlx cache.
#
# Run from each crate directory so the macros resolve that crate's `.sqlx/`
# rather than the workspace root cache — that is the cache crates.io builds
# against. `cargo package` cannot be used here: pre-publish, the workspace's
# own path dependencies do not yet exist at the new version on the index, so
# it fails on resolution for reasons unrelated to the SQLx cache.
# The crate set is the one `sqlx-prepare-publish` prepares (`sqlx-prepare.sh list`).
sqlx-verify-offline:
    #!/usr/bin/env bash
    set -euo pipefail
    mapfile -t crates < <(scripts/sqlx-prepare.sh list)
    echo "Verifying offline compilation for ${#crates[@]} SQLx crates..."
    echo ""
    for crate in "${crates[@]}"; do
        echo "  Checking $crate..."
        (cd "$crate" && SQLX_OFFLINE=true cargo check --all-features)
    done
    echo ""
    echo "All crates verified for offline compilation!"

# Reject imperative SQL in declarative schema files
lint-schema *ARGS:
    ./scripts/lint-schema.sh {{ARGS}}

# Reject inline SQL and hand-built migrations in extension.rs files
lint-extensions *ARGS:
    ./scripts/lint-extensions.sh {{ARGS}}

# Judge the migrations added since the last release against the large-table
# rules (NOT VALID constraints, CONCURRENTLY indexes, bounded bulk writes).
lint-migrations *ARGS:
    ./scripts/lint-migrations.sh {{ARGS}}

# Check production comment syntax and Rustdoc placement; review meaning per AGENTS.md.
lint-comments *ARGS:
    ./scripts/lint-inline-comments.sh {{ARGS}}

# Reject test-only seams (test features, test_api modules, unreachable_pub) in production crates
lint-test-seams *ARGS:
    ./scripts/lint-test-seams.sh {{ARGS}}

# Reject test-crate source files that no crate root reaches, which never compile
lint-orphan-tests *ARGS:
    python3 ./scripts/lint-orphan-tests.py {{ARGS}}

# Reject tests that return early on a missing prerequisite without saying so
lint-silent-skips *ARGS:
    ./scripts/lint-silent-skips.sh {{ARGS}}

# Reject inline `#[cfg(test)] mod tests` — tests belong in crates/tests/.
# Covers bin/bridge, which no root `--workspace` invocation reaches.
lint-inline-tests *ARGS:
    ./scripts/lint-inline-tests.sh {{ARGS}}

# Reject upward crate dependencies and cycles in the layer stack
lint-layers:
    ./scripts/lint-layers.sh

# Reject a kernel crate depending on a domain or entry crate, and an entry crate on cli/api
lint-kernel-deps:
    python3 ./scripts/lint-kernel-deps.py

# Reject a unit taxonomy violation: a non-device crate naming a device crate, a device crate naming anything but a device crate or a non-server-only kernel shared crate, a domain crate naming a view crate, the phone closure leaving its units, or a package without a unit row
lint-taxonomy:
    python3 ./scripts/lint-taxonomy.py

# Reject a product brand or a moved product type name (scripts/product-names.txt) in core source
lint-product-names:
    python3 ./scripts/lint-product-names.py

# Reject a module of systemprompt-engine or systemprompt-harness naming a module that comes after it in the crate's order
lint-module-order:
    python3 ./scripts/lint-module-order.py

# Reject a target-system cfg (windows, unix, target_os, target_family, target_vendor, target_env) outside a `platform` module of a device crate
lint-platform-confinement *ARGS:
    python3 ./scripts/lint-platform-confinement.py {{ARGS}}

# Fail on a tool, workspace, language-server or MCP effect that bypasses the execution environment
lint-environment-effects *ARGS:
    python3 ./scripts/lint-environment-effects.py {{ARGS}}

# Reject a capability feature cfg anywhere but a mod declaration or the facade
lint-capability-cfg:
    python3 ./scripts/lint-capability-cfg.py

# Reject an HTTP or CLI stack a domain crate links outside a router, http or cli feature
lint-domain-protocol-deps:
    python3 ./scripts/lint-domain-protocol-deps.py

# Reject a dependency from one capability unit of units.txt on another
lint-capability-deps:
    python3 ./scripts/lint-capability-deps.py

# Reject hidden handoff constructors called outside their owners, and facade re-exports of handoff fns
lint-hidden-constructors:
    python3 ./scripts/lint-hidden-constructors.py

# Reject the inventory crate anywhere in the root workspace (bin/bridge excluded)
lint-no-inventory:
    python3 ./scripts/lint-no-inventory.py

# Reject type names and string owner literals in the api mount and cli kernel
lint-kernel-identity:
    python3 ./scripts/lint-kernel-identity.py

# Reject a Contributions method that hands out stored entries
lint-contributions-surface:
    python3 ./scripts/lint-contributions-surface.py

# Core ships no third-party frontend code (vendor dirs, package.json, .wasm,
# external script URLs); see the script header.
check-no-vendor *ARGS:
    ./scripts/check-no-vendor.sh {{ARGS}}

# One EnforcementMode and one ServiceStatus vocabulary; copies fail
lint-mode-enums *ARGS:
    ./scripts/lint-mode-enums.sh {{ARGS}}

# Each CHECK-constrained vocabulary column agrees with its Rust enum; no status literals in query! strings
lint-sql-vocab:
    ./scripts/lint-sql-vocab.sh

# Reject ad-hoc Repository::new() outside composition roots
lint-repo-construction *ARGS:
    ./scripts/lint-repo-construction.sh {{ARGS}}

# Every released version in CHANGELOG.md must carry its v<version> tag
check-release-tag:
    ./scripts/check-release-tag.sh

# Every crate whose sources changed since the last release must say so: a
# changelog.d fragment names it, or its CHANGELOG.md carries the release heading.
check-crate-changelogs:
    ./scripts/check-crate-changelogs.sh

# Every changelog.d fragment is valid (changelog.d/README.md).
changelog-check:
    python3 scripts/changelog-assemble.py --check

# Regenerate every committed derivative: migrate the test database, the .sqlx
# caches (+ audit), the hakari crate and every workspace lockfile, then prove it
# with `build-offline`. `--allow-prune` lets a cache shrink, `--no-proof` skips
# the build, `--dry-run` prints the plan (scripts/regen.sh).
regen *ARGS:
    bash scripts/regen.sh {{ARGS}}

# This editor session's own migrated database (`systemprompt_test_<NAME>`, NAME
# defaulting to the worktree directory), never the shared `systemprompt_test`.
# Prints the exports to evaluate: eval "$(just test-db-editor)".
test-db-editor NAME="":
    bash scripts/test-db.sh --editor {{NAME}}

# Every published version string must match [workspace.package].version
check-version-strings:
    ./scripts/check-version-strings.sh

# Tracked lockfiles must resolve systemprompt crates from the workspace or crates.io
check-lockfile-registry:
    ./scripts/check-lockfile-registry.sh

# Every workspace of `workspaces` must resolve with --locked
check-lockfiles-locked:
    ./scripts/check-lockfiles-locked.sh

# Each per-unit allowlist is at its row ceiling, and no ceiling rose since the last release
lint-allowlist-ceilings:
    python3 -B scripts/lib/gate_scope.py check-ceilings

# Reject `From` impls that only restate the same fields, which say two types are one
lint-field-copy-from *ARGS:
    python3 ./scripts/lint-field-copy-from.py {{ARGS}}

# Every source gate, listed in scripts/check-gates.txt and run to completion by
# the source-gate phase of scripts/gate.sh in full mode (one red gate cannot
# hide the rest; a summary names every failure). quality.yml's `source-gates`
# matrix runs the same list through `scripts/gate.sh --only gates --group <job>`
# (the job column of scripts/gate-scopes.txt), so a gate listed there runs in CI
# without a workflow edit. `check-release-tag`, `check-crate-changelogs`,
# `lint-test-hack` and `bridge-bindings-check` are release-shaped (full history,
# cargo-hakari, a bridge build) and stay CI-only by design.
check-gates:
    bash scripts/gate.sh --full --only gates

# The one gate entry point (scripts/gate.sh): fmt, clippy, doc, source gates,
# script tests and test shards, scoped by scripts/affected.py. Extra arguments
# pass through: `--only fmt,gates`, `--skip tests,doc`, `--dry-run`.
# A crate and its reverse closure.
gate-unit CRATE *ARGS:
    bash scripts/gate.sh --unit {{CRATE}} {{ARGS}}

# Everything that differs from the merge-base with origin/future or origin/next,
# uncommitted and untracked files included.
gate-changed *ARGS:
    bash scripts/gate.sh --changed {{ARGS}}

# Every phase over the whole repository.
gate-full *ARGS:
    bash scripts/gate.sh --full {{ARGS}}

# A public, code-only repository: a tracked prose file outside the sanctioned set
# (README/CHANGELOG, root AGENTS/CLAUDE/SECURITY, documentation/, the scripts/
# allowlists, test fixtures and the vendored A2A spec) is a status/plan/report
# doc that leaked in, as is a status/plan/report/summary/progress/findings-named
# prose file anywhere.
lint-repo-hygiene:
    ./scripts/lint-repo-hygiene.sh

# Every source gate, then a workspace check
check: check-gates
    cargo check --workspace --keep-going

# Verify publishable caches without the development cache or warm workspace outputs.
check-offline:
    bash scripts/check-offline.sh

# Format code on the pinned nightly (rustfmt.toml uses unstable options).
# Covers the separate `crates/tests` and `bin/bridge` workspaces too — `--all`
# stops at the manifest it is invoked from, so each must be named explicitly.
fmt:
    cargo +{{NIGHTLY}} fmt --all
    cd crates/tests && cargo +{{NIGHTLY}} fmt --all
    cargo +{{NIGHTLY}} fmt --manifest-path bin/bridge/Cargo.toml --all

# Check formatting without making changes (main + test + bridge workspaces).
format-check:
    cargo +{{NIGHTLY}} fmt --all -- --check
    cd crates/tests && cargo +{{NIGHTLY}} fmt --all -- --check
    cargo +{{NIGHTLY}} fmt --manifest-path bin/bridge/Cargo.toml --all -- --check

# Build rustdoc with warnings as errors (main + test workspace).
# `--workspace` stops at the manifest it is invoked from, so the test
# crates need their own pass — without it their `//!` heads go unchecked and
# intra-doc links rot silently.
# The test-workspace pass is local-only: the test workspace ships no `.sqlx`
# cache, so its `query!` fixtures need DATABASE_URL at a migrated database.
# CI's docs job runs offline and covers the main and bridge workspaces.
doc-check:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
    RUSTDOCFLAGS="-D warnings" cargo doc --manifest-path bin/bridge/Cargo.toml --no-deps
    cd crates/tests && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Run clippy linter with strict settings (main workspace).
# The separate `crates/tests` workspace is clippied by `just style-check`
# locally and by quality.yml's `lint-tests` job, which migrates a disposable
# database for its `query!` fixtures.
# `--keep-going` mirrors CI: a compile error in one crate must not hide the
# clippy findings in every crate behind it (0.51.0 lost a gate round that way).
lint: lint-bridge lint-bridge-native-tests lint-device-native-tests
    cargo clippy --workspace --all-targets --all-features --keep-going -- -D warnings

# `bin/bridge` is its own workspace, so the root `--workspace` clippy above
# never sees it.
#
# This lints the HOST target only. On Linux that configures out `src/gui/**`
# entirely (`lib.rs` gates `pub mod gui` on windows/macos), along with winproc,
# the Windows registry store, the keystore backends and the Windows/macOS
# scheduler code — so a green run here says nothing about any of them. CI does
# cover them, natively on both platforms, in quality.yml's `bridge-native`
# matrix; locally, use `just lint-bridge-native`.
lint-bridge:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo clippy --manifest-path bin/bridge/Cargo.toml -p systemprompt-bridge --all-targets --all-features --keep-going -- -D warnings
    if [ "$(uname -s)" = "Linux" ]; then
        echo "note: src/gui/** and the Windows/macOS-only modules were configured out of that run."
        echo "note: run 'just lint-bridge-native' before calling desktop work done."
    fi

# Lint the bridge code the host target configures out. On Linux this is the
# Windows cfg set via a cross-target check (clippy does not link, but the
# aws-lc-sys build script compiles C, so the mingw compiler
# `x86_64-w64-mingw32-gcc` must be installed); macOS cannot be linted from Linux
# at all, because the aws-lc-sys and objc2-exception-helper build scripts need a
# real cc — CI's `bridge-native` job covers that on a mac runner.
lint-bridge-native: lint-bridge-native-tests
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$(uname -s)" = "Linux" ]; then
        command -v x86_64-w64-mingw32-gcc >/dev/null \
            || { echo "error: x86_64-w64-mingw32-gcc not found (apt install gcc-mingw-w64-x86-64)" >&2; exit 1; }
        rustup target add x86_64-pc-windows-gnu
        cargo clippy --manifest-path bin/bridge/Cargo.toml -p systemprompt-bridge \
            --all-targets --all-features --keep-going --target x86_64-pc-windows-gnu -- -D warnings
        echo "note: macOS-only code is unlinted here; quality.yml's bridge-native job covers it."
    else
        cargo clippy --manifest-path bin/bridge/Cargo.toml -p systemprompt-bridge \
            --all-targets --all-features --keep-going -- -D warnings
    fi

# The native quality matrix compiles the bridge test crates with no database
# (SQLX_OFFLINE=true). Nothing on Linux mirrored that until 0.51.0 lost a gate
# round to a DB-backed fixture pulled into `bridge/install`. This is the
# offline build of exactly the crates quality.yml runs
# (scripts/bridge-native-crates.txt); the run itself stays on the native OS.
lint-bridge-native-tests:
    ./scripts/bridge-native-tests.sh --no-run

# The same offline build for the test crates of the lifted device crates
# (scripts/device-native-crates.txt), which quality.yml's `device-native` job
# runs on Windows and macOS when a change reaches them.
lint-device-native-tests:
    ./scripts/bridge-native-tests.sh --list scripts/device-native-crates.txt --no-run

# Cheap, script-only form of the same failure: none of the native test crates
# may reach systemprompt-test-fixtures or a `sqlx::query*!` user, even
# transitively within crates/tests.
lint-native-test-deps:
    ./scripts/lint-native-test-deps.sh

# Regenerate crates/tests/common/hack (the test workspace's feature-unification
# crate) and the dependency line each test crate carries on it. Run after a
# dependency or feature change in crates/tests or in a crate it tests.
test-hack:
    cd crates/tests && cargo hakari generate && cargo hakari manage-deps --yes

# The committed hack crate matches what `just test-hack` would write.
lint-test-hack:
    cd crates/tests && cargo hakari generate --diff && cargo hakari manage-deps --dry-run

# The bridge mirrors the root [workspace.lints] tables by hand (standalone
# workspace, no inheritance). Fail when the copies drift.
lint-bridge-lints-sync:
    ./scripts/lint-bridge-lints-sync.sh

# An undefined `var(--sp-*)` in the bridge UI drops the whole declaration
# silently — no console error, no build failure, just a rule that stops
# applying. Fail on it instead.
lint-bridge-css-tokens:
    ./scripts/lint-bridge-css-tokens.sh

# `t()` returns undefined for a key the catalogue does not carry, so an id that
# exists in the tree and not in bridge.ftl renders the English fallback -- and a
# `t()` written without one renders the string "undefined". Both are invisible
# until a user reports it, which is how `status-cloud-reach-label` shipped.
lint-bridge-i18n:
    ./scripts/lint-bridge-i18n.sh

# The web tree is plain ES modules -- no bundler, no type checker -- so a helper
# used without importing it is not a build error, it is a ReferenceError at
# first render that takes the whole pane down. `sp-profile.js` and
# `sp-activity-log.js` both shipped calling `t(...)` with no `import { t }`.
lint-bridge-js-imports *ARGS:
    ./scripts/lint-bridge-js-imports.sh {{ARGS}}

# The bridge owns no console (`windows_subsystem = "windows"`), so a console
# child spawned without CREATE_NO_WINDOW gets its own window and the foreground.
# The tray redraw asked `schtasks` on every 30s probe tick, flashing a console at
# the user twice a minute and eating their keystrokes.
lint-bridge-no-window *ARGS:
    ./scripts/lint-bridge-no-window.sh {{ARGS}}

# The device crates are linked into a binary that owns no console, so every
# spawn in them sets CREATE_NO_WINDOW: tools, MCP servers, language servers and
# formatters would otherwise each flash a console window on Windows.
lint-device-no-window *ARGS:
    ./scripts/lint-device-no-window.sh {{ARGS}}

# The lifted device crates and their tests name no project listed in
# scripts/foreign-names.txt, in a file or in a path.
lint-foreign-names:
    ./scripts/lint-foreign-names.sh

# The IPC envelope's TypeScript bindings under bin/bridge/bindings/ are
# generated by ts-rs; `bridge-bindings-check` fails when a variant renamed in
# Rust leaves them stale.
bridge-bindings:
    cd crates/tests && TS_RS_EXPORT_DIR="$(pwd)/../../bin/bridge/bindings" cargo test -q -p systemprompt-bridge-ts-export-tests export_bindings -- --ignored

bridge-bindings-check:
    ./scripts/check-bridge-bindings.sh

# Every state on the GUI wire ships beside a verdict Rust computed. A JS branch
# on a state's *name* is how the Home card called four healthy MCP servers
# broken while Status, deriving it separately, called them fine.
lint-bridge-verdicts *ARGS:
    ./scripts/lint-bridge-verdicts.sh {{ARGS}}

# The bridge is one crate, so `lint-layers` (a cargo-graph walk) cannot see
# its module structure; it had integration ⇄ sync, integration ⇄ install and
# a host installer reaching up into `gui`. This declares the module order and
# fails on any `crate::<module>` reference that points upward.
lint-bridge-layers *ARGS:
    ./scripts/lint-bridge-layers.sh {{ARGS}}

# The bridge's service state lives on `BridgeContext`, built once and
# injected. A `static X: OnceLock<..>` can hold one value per process — the
# reason one test crate existed per proxy start outcome. Fail on any new one
# outside the script's reasoned allowlist.
lint-bridge-globals *ARGS:
    ./scripts/lint-bridge-globals.sh {{ARGS}}

# Core service state lives on AppContext (and the server, gateway and bridge
# roots), built once and injected. A `static X: OnceLock<..>` in a production
# crate fails unless its package's gates/lint-core-globals.allow names it with a reason.
# `just lint-core-globals ROOT...` scans other roots (the installs).
lint-core-globals *ARGS:
    ./scripts/lint-core-globals.sh {{ARGS}}

# A field has one wire name: `#[serde(alias = ...)]` fails unless
# its package's gates/lint-serde-aliases.allow names it with a vendor reason. The same
# gate rejects a bare `8080`/`5432` outside `systemprompt_models::defaults`.
lint-serde-aliases *ARGS:
    ./scripts/lint-serde-aliases.sh {{ARGS}}

# The root-walking gates scan the roots they are given and default to core;
# this proves both against a fixture tree per script.
test-scripts:
    bash scripts/test-scripts.sh

# Crate-closure counts per facade composition (no compile); `just build-report full` builds and measures.
build-report mode="closure":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "{{mode}}" = full ]; then bash scripts/build-report.sh; else bash scripts/build-report.sh --closure-only --offline; fi

# The web tree has no bundler or type checker, so a file is only ever reviewed
# by reading it. The standard caps JS at 150 lines and CSS at 300; this makes
# the cap a failure instead of a note, so files are split before they sprawl.
lint-bridge-file-size *ARGS:
    ./scripts/lint-bridge-file-size.sh {{ARGS}}

# A bridge host id is spelled only in HostKind (and its web mirror host-ids.js).
lint-host-ids *ARGS:
    ./scripts/lint-host-ids.sh {{ARGS}}

check-removed-config-names *ARGS:
    ./scripts/check-removed-config-names.sh {{ARGS}}

# A systemprompt header name is spelled once, in identifiers::headers or the bridge's headers.rs.
lint-header-literals *ARGS:
    ./scripts/lint-header-literals.sh {{ARGS}}

# A bridge-facing gateway path is spelled once, in ApiPaths.
lint-path-literals *ARGS:
    ./scripts/lint-path-literals.sh {{ARGS}}

# Reject unverified sqlx::query calls outside the allowlist
lint-sqlx *ARGS:
    ./scripts/check-sqlx.sh {{ARGS}}

# Reject inline `map_err(|e| ApiError::ctor(...))` at HTTP call sites.
# HTTP status mapping belongs in an entry-local error type's From impls;
# call sites propagate with bare `?` so the variant decides the status.
lint-http-errors *ARGS:
    ./scripts/check-http-errors.sh {{ARGS}}

# Reject `let _ = <expr>.unwrap()/.expect()` in the test workspace.
# A discarded fallible result runs the code for its panic side effect but
# asserts nothing — bind the result and assert, or annotate a deliberate
# side-effect call with `// lint-ok: no-assert <reason>`.
lint-test-value *ARGS:
    ./scripts/check-test-value.sh {{ARGS}}

# Reject UserId::admin() outside the sanctioned bootstrap call sites.
# The sentinel is reserved for the actor model, the bootstrap CLI, the
# scheduler default config, the MCP server registry, and the LogActor
# platform-event constructor. Any other call site bypasses the actor
# typing and silently attributes work to the platform owner.
lint-no-untyped-admin *ARGS:
    ./scripts/lint-no-untyped-admin.sh {{ARGS}}

# Every Cargo workspace in the repo. `bin/bridge` and `crates/tests*` are excluded
# from the root workspace, so a bare root-level scan silently skips them — which is
# how a 7.5-high advisory sat unnoticed in the bridge lockfile. Keep this list in
# sync with the tracked Cargo.lock files (`git ls-files '*Cargo.lock'`).
workspaces := ". bin/bridge crates/tests crates/tests/bench crates/tests/fuzz crates/tests/loadtest crates/tests/mock-inference scripts/rust-contracts"

# Run cargo-deny across every workspace: licenses, advisories, bans, sources.
# All workspaces share the root deny.toml so the ignore rationales live in one file.
deny:
    #!/usr/bin/env bash
    set -euo pipefail
    # Stay in the repo root and point cargo-deny at each manifest, so the root
    # deny.toml is the config it discovers. `--config` has moved between global
    # and subcommand scope across cargo-deny releases; `--manifest-path` has not.
    for w in {{ workspaces }}; do
        echo "==> cargo deny: $w"
        cargo deny --manifest-path "${w%/}/Cargo.toml" check
    done

# Run cargo-audit across every workspace, on top of `just deny`.
#
# Both read the same RustSec database, but cargo-deny's `advisories` check does not
# surface advisories flagged `informational = "unsound"`, so those were invisible.
# cargo-audit does, and the script runs it with `--deny unsound` so a new one fails.
#
# The reason cargo-audit was dropped before — two ignore lists drifting apart — is
# handled by generating the `--ignore` flags from `deny.toml` on every run. There is
# still exactly one place a suppression is written down, and it is `deny.toml`.

# Run cargo-audit across every workspace (catches `unsound` advisories cargo-deny hides)
audit:
    ./scripts/cargo-audit-all.sh {{ workspaces }}

# Detect unused dependencies across every workspace. A source gate: the `release`
# group of scripts/gate.sh runs it locally and in quality.yml alike.
machete:
    #!/usr/bin/env bash
    set -euo pipefail
    for w in {{ workspaces }}; do
        echo "==> cargo machete: $w"
        (cd "$w" && cargo machete)
    done

# Build every feature powerset (catches facade-flag drift)
hack:
    cargo hack --workspace --feature-powerset --depth 2 check

# Reject production source files exceeding 300 lines, `//!` head included
# (excludes target/ and crates/tests/; covers the crates, the facade and the
# bridge). A module head is part of the file a reviewer reads; a 120-line
# head over a 290-line body is a 410-line file.
#
# It prints the offenders largest-first and fails; awk returns 0 whether or not
# it matched, so the exit status is set explicitly.
file-size:
    #!/usr/bin/env bash
    set -euo pipefail
    over=$(find crates systemprompt/src bin/bridge/src -name '*.rs' -not -path '*/target/*' -not -path '*/tests/*' \
        | xargs -r awk '{n[FILENAME]++} END {for (f in n) if (n[f]>300) print n[f], f}' \
        | sort -rn)
    if [ -n "$over" ]; then
        echo "$over"
        echo
        echo "file-size: $(echo "$over" | wc -l) file(s) over the 300-line limit." >&2
        exit 1
    fi
    echo "file-size: no source file exceeds 300 lines"

# Every test crate is in a shard group of scripts/test-shard.sh, so CI runs it
check-test-shards:
    bash scripts/test-shard.sh --check

# Verify every production file has a doc head + BSL-1.1 license reference
check-headers *ARGS:
    ./scripts/check-file-headers.sh {{ARGS}}

# Run all style checks (format, clippy, sqlx allowlist, HTTP errors, test workspace, rustdoc)
style-check:
    #!/usr/bin/env bash
    set -e
    echo "🎨 Running style checks..."
    echo ""
    echo "1️⃣  Checking code formatting..."
    cargo +{{NIGHTLY}} fmt --all -- --check
    cargo +{{NIGHTLY}} fmt --manifest-path bin/bridge/Cargo.toml --all -- --check
    echo ""
    echo "2️⃣  Running clippy linter..."
    cargo clippy --workspace --all-targets --all-features --keep-going -- -D warnings
    echo ""
    echo "3️⃣  Checking sqlx::query allowlist..."
    ./scripts/check-sqlx.sh
    echo ""
    echo "4️⃣  Checking HTTP error propagation..."
    ./scripts/check-http-errors.sh
    echo ""
    echo "5️⃣  Checking the test workspace (fmt + clippy + compile)..."
    (cd crates/tests && cargo +{{NIGHTLY}} fmt --all -- --check)
    (cd crates/tests && cargo clippy --workspace --all-targets --all-features --keep-going -- -D warnings)
    (cd crates/tests && cargo test --workspace --no-run)
    echo ""
    echo "6️⃣  Building rustdoc (both workspaces)..."
    just doc-check
    echo ""
    echo "✅ All style checks passed!"

# Run the test workspace with cargo test. DB-backed tests and the sqlx macros
# in their fixtures need DATABASE_URL at a migrated database; `just test-shard`
# sets that up and matches CI.
unit-test *ARGS:
    cargo test --manifest-path crates/tests/Cargo.toml --workspace {{ARGS}}

# Check unit test compilation without running
unit-check:
    cargo check --manifest-path crates/tests/Cargo.toml --workspace --tests

# Run unit tests for a specific crate (e.g., just unit-test-crate systemprompt-agent-tests)
unit-test-crate CRATE *ARGS:
    cargo test --manifest-path crates/tests/Cargo.toml -p {{CRATE}} {{ARGS}}

# Real-DNS SSRF cases (security test 02): resolve cloud-metadata hostnames and
# assert the guarded resolver refuses them. Needs outbound DNS; skipped otherwise.
test-ssrf-live:
    SP_SSRF_NET_TESTS=1 cargo nextest run --manifest-path crates/tests/Cargo.toml \
        -p systemprompt-models-tests -E 'test(ssrf)' --no-capture

# Run property-based tests (proptest)
property-test *ARGS:
    cargo test --manifest-path crates/tests/Cargo.toml -p systemprompt-property-tests {{ARGS}}

# Run protocol contract tests
contract-test *ARGS:
    cargo test --manifest-path crates/tests/Cargo.toml -p systemprompt-contract-tests {{ARGS}}

# Run concurrency tests
concurrency-test *ARGS:
    cargo test --manifest-path crates/tests/Cargo.toml -p systemprompt-concurrency-tests {{ARGS}}

# Mutation-test one production crate against its test-workspace suite
# (e.g. just mutants crates/infra/security systemprompt-security-tests).
# Hours per crate; mutates the tree in-place (auto-reverted) — run it in a
# spare checkout, and export DATABASE_URL at a fresh migrated DB first.
mutants DIR TESTPKG *ARGS:
    cd {{DIR}} && cargo mutants --in-place --baseline=skip \
        --test-tool=nextest \
        --test-package {{TESTPKG}} \
        --cargo-test-arg --manifest-path={{justfile_directory()}}/crates/tests/Cargo.toml \
        --timeout 300 {{ARGS}}

# Run criterion benchmarks
bench *ARGS:
    cargo bench --manifest-path crates/tests/bench/Cargo.toml {{ARGS}}

# Run a specific fuzz target (e.g., just fuzz fuzz_jsonrpc_parse 60)
fuzz TARGET DURATION="60":
    cargo fuzz run --fuzz-dir crates/tests/fuzz {{TARGET}} -- -max_total_time={{DURATION}}

# Run load tests (requires running server: cd ../systemprompt-web && just start)
loadtest SCENARIO="all" PROFILE="ci" *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --scenario {{SCENARIO}} --profile {{PROFILE}} {{ARGS}}

# Run the mock internal inference server (stands in for the customer's endpoint)
mock-inference *ARGS:
    cargo run --manifest-path crates/tests/mock-inference/Cargo.toml -- {{ARGS}}

# Run load tests against the air-gapped profile (strict thresholds)
loadtest-airgap *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --profile airgap {{ARGS}}

# Run the staged-ramp load test (100->250->500->1000 users)
loadtest-scaled *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --profile scaled {{ARGS}}

# Run the soak load test (~20 users sustained ~1h)
loadtest-soak *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --profile soak {{ARGS}}

# Run the spike load test (baseline -> ~800 burst -> recovery)
loadtest-spike *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --profile spike {{ARGS}}

# Run a load test fanned out across replica base URLs (comma-separated)
loadtest-distributed NODES *ARGS:
    cargo run --manifest-path crates/tests/loadtest/Cargo.toml -- --nodes {{NODES}} {{ARGS}}

# Generate line-coverage summary for the workspace.
#
# Uses the workflow's test shards and source exclusions. Instrumented binaries
# share coverage-report/target (override with COVERAGE_TARGET_DIR); the migration
# tool uses crates/tests/target unless COVERAGE_MIGRATE_BIN supplies an executable.
# DATABASE_URL supplies connection settings and a disposable database prefix.
# Each run resets <database>_cov_build and <database>_cov_<shard> databases.
# Tests compile once against the migrated build database, then run from nextest
# metadata against isolated shard databases. Reports include text, JSON and LCOV.
# Instrumentation bypasses compiler wrappers and configured linker rustflags.
# CARGO_BUILD_JOBS defaults to 2 to limit concurrent compiler/linker memory use.
#
# --ignore-filename-regex also excludes sixteen process-entry files (twelve
# CLI, three domain supervisors, one bridge installer) — see the matching
# comment in .github/workflows/coverage.yml and keep the two regexes in sync.
# Each is a supervisor whose body is `spawn a subprocess / long-running
# server and wait`; there is no seam to drive one from a test without
# actually booting the thing it supervises. A file qualifies only if it
# cannot execute in-process at all — merely lacking a test is not enough,
# which is why the interactive dialoguer paths stay in the denominator.
# They are listed explicitly rather than by directory so that ordinary
# testable code added alongside them still counts. Keep this list in
# sync with the report and HTML filters and .github/workflows/coverage.yml:
#
#   commands/infrastructure/services/serve.rs      — blocking API server boot
#   entry/cloud/src/cli/deploy/pipeline/orchestrator.rs — drives a live Fly deploy
#   entry/cloud/src/cli/deploy/pipeline/artifacts.rs    — shells out to docker build
#   commands/admin/setup/docker.rs                 — spawns docker daemon setup
#   commands/admin/setup/docker_database.rs        — spawns a postgres container
#   entry/cloud/src/cli/backup/client.rs                — streams a live backup socket
#   commands/admin/setup/docker_compose.rs         — renders and runs compose
#   entry/cloud/src/cli/tenant/docker/container.rs      — drives live docker containers
#   agent/services/agent_orchestration/orchestrator/daemon.rs — supervises agents
#   bin/bridge/src/update/install/linux.rs         — replaces the running binary
coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    ROOT="$(pwd)"
    PROFDIR="$ROOT/coverage-report/profraw"
    TDIR="${COVERAGE_TARGET_DIR:-$ROOT/coverage-report/target}"
    : "${CARGO_BUILD_JOBS:=2}"
    : "${CARGO_PROFILE_DEV_DEBUG:=0}"
    : "${CARGO_INCREMENTAL:=0}"
    export CARGO_BUILD_JOBS CARGO_PROFILE_DEV_DEBUG CARGO_INCREMENTAL
    rm -rf "$PROFDIR" "$ROOT/coverage-report/tests.profdata"
    mkdir -p "$PROFDIR"

    cd crates/tests

    echo "==> Running instrumented test suite (target dir: $TDIR)"
    # Setting RUSTFLAGS env replaces target.<triple>.rustflags entirely
    # (cargo's flag-resolution order), which is exactly what we want:
    # the parent config's `-C link-arg=-fuse-ld=mold` is dropped and
    # the default linker handles the link. We can NOT use cargo-llvm-cov
    # here — it MERGES target rustflags into RUSTFLAGS internally, so
    # mold gets re-injected and silently strips the profile-runtime
    # constructors, producing zero profraw files at runtime.
    #
    # CARGO_BUILD_RUSTC_WRAPPER="" disables sccache (otherwise it
    # returns cached uninstrumented rlibs and the test binaries link
    # __llvm_profile_runtime but record no counters).
    #
    # CARGO_BUILD_JOBS caps concurrent linker invocations: instrumented test
    # binaries can exceed 2GB and the default ld OOM-kills under
    # 32-way parallelism even on 23GB RAM.
    # Build the `systemprompt` binary from the main workspace under the same
    # instrumentation flags so subprocess tests can invoke it and contribute
    # coverage. The binary belongs to the `systemprompt` facade crate, which
    # the crates/tests workspace does not build as a binary.
    echo "==> Building instrumented systemprompt binary from main workspace"
    (cd "$ROOT" && CARGO_BUILD_RUSTC_WRAPPER="" RUSTC_WRAPPER="" \
        CARGO_TARGET_DIR="$TDIR" \
        LLVM_PROFILE_FILE="$PROFDIR/%m%c.profraw" \
        RUSTFLAGS="-C instrument-coverage -C llvm-args=--runtime-counter-relocation" \
        cargo build -p systemprompt --bin systemprompt --features reference --jobs "$CARGO_BUILD_JOBS")
    export SYSTEMPROMPT_BIN="$TDIR/debug/systemprompt"

    # bin/bridge is its own workspace, so neither build above produces it. The
    # black-box suite spawns it via SP_BRIDGE_BIN and skips silently when the
    # path is absent, which is why bin/bridge/src/cli measured 66%. The spawned
    # process inherits LLVM_PROFILE_FILE, so its counters pool with the rest.
    echo "==> Building instrumented systemprompt-bridge binary"
    (cd "$ROOT" && CARGO_BUILD_RUSTC_WRAPPER="" RUSTC_WRAPPER="" \
        CARGO_TARGET_DIR="$TDIR" \
        LLVM_PROFILE_FILE="$PROFDIR/%m%c.profraw" \
        RUSTFLAGS="-C instrument-coverage -C llvm-args=--runtime-counter-relocation" \
        cargo build --manifest-path bin/bridge/Cargo.toml --bin systemprompt-bridge --jobs "$CARGO_BUILD_JOBS")
    export SP_BRIDGE_BIN="$TDIR/debug/systemprompt-bridge"

    # DATABASE_URL is required by subprocess_full.rs and other tests that
    # invoke the systemprompt binary through full SecretsBootstrap; without
    # it those tests early-return and produce no coverage.
    #
    # It must point at a disposable, freshly-migrated database, exactly as
    # coverage.yml does; the shared dev `systemprompt-web` DB carries
    # web-project triggers that fail core tests. The default URL carries no
    # password: psql and sqlx read it from PGPASSWORD or ~/.pgpass.
    #
    # %m%c (continuous mode, no %p): with per-PID files, PID reuse across the
    # ~18k nextest processes silently overwrites earlier profraws — tests
    # covered only by a single low-frequency process read as uncovered. One
    # mmap-shared file per module signature makes counter updates atomic and
    # mirrors coverage.yml.
    : "${DATABASE_URL:=postgres://systemprompt_admin@localhost:5432/systemprompt_coverage}"
    cov_base="${DATABASE_URL%/*}"
    cov_name="${DATABASE_URL##*/}"
    cov_db_prefix="${cov_name}_cov"
    if [ -n "${COVERAGE_MIGRATE_BIN:-}" ]; then
        MIGRATE_BIN="$COVERAGE_MIGRATE_BIN"
        test -x "$MIGRATE_BIN"
    else
        echo "==> Building migration tool"
        (cd "$ROOT/crates/tests" && SQLX_OFFLINE=true \
            CARGO_TARGET_DIR="$ROOT/crates/tests/target" \
            CARGO_BUILD_RUSTC_WRAPPER="" RUSTC_WRAPPER="" \
            cargo build -p systemprompt-test-migrate --release \
            --jobs "$CARGO_BUILD_JOBS")
        MIGRATE_BIN="$ROOT/crates/tests/target/release/systemprompt-test-migrate"
    fi
    COVERAGE_BINARIES_METADATA="$ROOT/coverage-report/binaries.json"
    COVERAGE_CARGO_METADATA="$ROOT/coverage-report/cargo-metadata.json"
    build_db="${cov_db_prefix}_build"
    build_url="${cov_base}/${build_db}"
    echo "==> Preparing metadata build database: $build_db"
    psql "${cov_base}/postgres" -v ON_ERROR_STOP=1 \
        -c "DROP DATABASE IF EXISTS \"${build_db}\" WITH (FORCE);" \
        -c "CREATE DATABASE \"${build_db}\";" >/dev/null
    SQLX_OFFLINE=true DATABASE_URL="$build_url" "$MIGRATE_BIN"
    echo "==> Recording reusable nextest metadata"
    CARGO_BUILD_RUSTC_WRAPPER="" RUSTC_WRAPPER="" \
        CARGO_TARGET_DIR="$TDIR" DATABASE_URL="$build_url" \
        SQLX_OFFLINE=false cargo metadata \
        --manifest-path "$ROOT/crates/tests/Cargo.toml" --format-version 1 \
        > "$COVERAGE_CARGO_METADATA"
    CARGO_BUILD_RUSTC_WRAPPER="" RUSTC_WRAPPER="" \
        CARGO_TARGET_DIR="$TDIR" DATABASE_URL="$build_url" \
        SQLX_OFFLINE=false \
        RUSTFLAGS="-C instrument-coverage -C llvm-args=--runtime-counter-relocation" \
        cargo nextest list --manifest-path "$ROOT/crates/tests/Cargo.toml" \
        --workspace --lib --bins --tests --list-type binaries-only \
        --message-format json > "$COVERAGE_BINARIES_METADATA"
    echo "==> Running each test shard against a fresh disposable database"
    FALLBACK_PROFILE_ARCHIVE=$(mktemp -d "$ROOT/coverage-report/preexisting-fallback.XXXXXX")
    QUARANTINED_PROFILE_COUNT=$(bash "$ROOT/scripts/quarantine-fallback-profraw.sh" \
        "$ROOT/crates/tests" "$FALLBACK_PROFILE_ARCHIVE" \
        "$ROOT/crates/tests/target" "$TDIR")
    echo "==> Quarantined $QUARANTINED_PROFILE_COUNT pre-run fallback profraw files in $FALLBACK_PROFILE_ARCHIVE"
    FALLBACK_PROFILE_MARKER="$ROOT/coverage-report/profile-run-start"
    touch "$FALLBACK_PROFILE_MARKER"
    for group in $(bash "$ROOT/scripts/test-shard.sh" --list); do
        db="${cov_db_prefix}_${group//-/_}"
        shard_url="${cov_base}/${db}"
        echo "==> Resetting coverage database: $db"
        psql "${cov_base}/postgres" -v ON_ERROR_STOP=1 \
            -c "DROP DATABASE IF EXISTS \"${db}\" WITH (FORCE);" \
            -c "CREATE DATABASE \"${db}\";" >/dev/null
        echo "==> Applying extension schemas for $group"
        SQLX_OFFLINE=true DATABASE_URL="$shard_url" "$MIGRATE_BIN"
        set +e
        CARGO_BUILD_RUSTC_WRAPPER="" \
            RUSTC_WRAPPER="" \
            CARGO_TARGET_DIR="$TDIR" \
            LLVM_PROFILE_FILE="$PROFDIR/%m%c.profraw" \
            RUSTFLAGS="-C instrument-coverage -C llvm-args=--runtime-counter-relocation" \
            SYSTEMPROMPT_BIN="$SYSTEMPROMPT_BIN" \
            SP_BRIDGE_BIN="$SP_BRIDGE_BIN" \
            COVERAGE_BINARIES_METADATA="$COVERAGE_BINARIES_METADATA" \
            COVERAGE_CARGO_METADATA="$COVERAGE_CARGO_METADATA" \
            NEXTEST_PROFILE=coverage \
            DATABASE_URL="$shard_url" \
            bash "$ROOT/scripts/test-shard.sh" "$group" \
            --bins --tests --no-fail-fast
        shard_status=$?
        set -e
        if [ "$shard_status" -ne 0 ]; then
            echo "warning: shard $group failed with status $shard_status"
            TEST_STATUS=1
        fi
    done

    FALLBACK_PROFILE_COUNT=$(bash "$ROOT/scripts/collect-fallback-profraw.sh" \
        "$ROOT/crates/tests" "$FALLBACK_PROFILE_MARKER" "$PROFDIR" \
        "$ROOT/crates/tests/target" "$TDIR")
    echo "==> Collected $FALLBACK_PROFILE_COUNT run-scoped fallback profraw files"

    PROFRAW_COUNT=$(find "$PROFDIR" -name "*.profraw" | wc -l)
    echo "==> Generated $PROFRAW_COUNT profraw files"

    LLVM_PROFDATA=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-profdata
    LLVM_COV=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-cov

    echo "==> Merging profile data"
    find "$PROFDIR" -name '*.profraw' > "$ROOT/coverage-report/profraw-list.txt"
    "$LLVM_PROFDATA" merge -sparse -f "$ROOT/coverage-report/profraw-list.txt" -o "$ROOT/coverage-report/tests.profdata"

    BINS=$(jq -r '."rust-binaries"[]."binary-path"' "$ROOT/coverage-report/binaries.json" | sort -u)
    SP_BIN="$TDIR/debug/systemprompt"
    [ -x "$SP_BIN" ] && BINS="$BINS $SP_BIN"
    BRIDGE_BIN="$TDIR/debug/systemprompt-bridge"
    [ -x "$BRIDGE_BIN" ] && BINS="$BINS $BRIDGE_BIN"
    OBJ_ARGS=""
    for b in $BINS; do OBJ_ARGS="$OBJ_ARGS --object $b"; done
    IGNORE_REGEX="(\.cargo|rustc|crates/tests|/debug/build/[^/]+/out/|$HOME/\.cargo|crates/domain/(agent/src/services/(a2a_server/standalone|agent_orchestration/orchestrator/daemon)|mcp/src/services/orchestrator/daemon)\.rs|crates/entry/cli/src/commands/(infrastructure/services/serve|admin/setup/docker(_database|_compose)?|plugins/run|admin/agents/run)\.rs|crates/entry/cloud/src/cli/(deploy/pipeline/(orchestrator|artifacts)|tenant/docker/container|backup/(client|mod))\.rs|bin/bridge/src/update/install/linux\.rs)"

    echo "==> Coverage report"
    "$LLVM_COV" report \
        --instr-profile="$ROOT/coverage-report/tests.profdata" \
        $OBJ_ARGS \
        --ignore-filename-regex="$IGNORE_REGEX" \
        --summary-only \
        | tee "$ROOT/coverage-report/coverage-summary.txt"

    "$LLVM_COV" export \
        --instr-profile="$ROOT/coverage-report/tests.profdata" \
        $OBJ_ARGS \
        --ignore-filename-regex="$IGNORE_REGEX" \
        --format=text --summary-only \
        > "$ROOT/coverage-report/coverage-summary.json"

    "$LLVM_COV" export \
        --instr-profile="$ROOT/coverage-report/tests.profdata" \
        $OBJ_ARGS \
        --ignore-filename-regex="$IGNORE_REGEX" \
        --format=lcov \
        > "$ROOT/coverage-report/lcov.info"

    echo ""
    echo "coverage-summary.txt: coverage-report/coverage-summary.txt"
    echo "coverage-summary.json: coverage-report/coverage-summary.json"
    echo "lcov.info: coverage-report/lcov.info"
    echo "For HTML report: just coverage-html"

    # Why: the report is produced first so the number stays available for
    # diagnosis, but a run whose tests failed measured a partial binary set and
    # must not exit 0 -- that reads as a healthy percentage of everything.
    if [ "${TEST_STATUS:-0}" -ne 0 ]; then
        echo "coverage: tests failed above; this figure describes a partial run" >&2
        exit 1
    fi

# Render coverage as a browsable HTML tree (requires `just coverage` first).
coverage-html:
    #!/usr/bin/env bash
    set -euo pipefail
    ROOT="$(pwd)"
    if [ ! -f "$ROOT/coverage-report/tests.profdata" ]; then
        echo "Run 'just coverage' first to generate profdata"
        exit 1
    fi
    LLVM_COV=$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-cov
    TDIR="${COVERAGE_TARGET_DIR:-$ROOT/coverage-report/target}"
    BINS=$(jq -r '."rust-binaries"[]."binary-path"' "$ROOT/coverage-report/binaries.json" | sort -u)
    SP_BIN="$TDIR/debug/systemprompt"
    [ -x "$SP_BIN" ] && BINS="$BINS $SP_BIN"
    BRIDGE_BIN="$TDIR/debug/systemprompt-bridge"
    [ -x "$BRIDGE_BIN" ] && BINS="$BINS $BRIDGE_BIN"
    OBJ_ARGS=""
    for b in $BINS; do OBJ_ARGS="$OBJ_ARGS --object $b"; done
    mkdir -p "$ROOT/coverage-report/html"
    "$LLVM_COV" show \
        --instr-profile="$ROOT/coverage-report/tests.profdata" \
        $OBJ_ARGS \
        --ignore-filename-regex="(\.cargo|rustc|crates/tests|/debug/build/[^/]+/out/|$HOME/\.cargo|crates/domain/(agent/src/services/(a2a_server/standalone|agent_orchestration/orchestrator/daemon)|mcp/src/services/orchestrator/daemon)\.rs|crates/entry/cli/src/commands/(infrastructure/services/serve|admin/setup/docker(_database|_compose)?|plugins/run|admin/agents/run)\.rs|crates/entry/cloud/src/cli/(deploy/pipeline/(orchestrator|artifacts)|tenant/docker/container|backup/(client|mod))\.rs|bin/bridge/src/update/install/linux\.rs)" \
        --format=html \
        --output-dir="$ROOT/coverage-report/html"
    echo "Coverage report: coverage-report/html/index.html"

# Clean coverage artifacts
coverage-clean:
    rm -rf coverage-report/

# Clean build artifacts
clean:
    cargo clean

# =============================================================================
# TESTING
# =============================================================================

# Run the library unit tests of the test workspace (crates/tests) against a
# fresh database: build the migrate tool OFFLINE first (the schema does not
# exist yet, so live query verification of its core-crate deps would fail; a
# build failure leaves the database intact), drop+recreate the target DB, apply
# every extension schema, then `cargo test --lib` LIVE
# against the migrated schema. Integration-test targets do not run here; CI's
# sharded nextest run is `just test-shard` / `just test-all-shards`. Override
# the target with TEST_DATABASE_URL; the default is a disposable
# `systemprompt_test` DB on the local server. The default URL carries no
# password: psql and sqlx read it from PGPASSWORD or ~/.pgpass.
test-rust *args:
    #!/usr/bin/env bash
    set -euo pipefail
    db="$(bash scripts/test-db.sh --print-url)"
    bash scripts/test-db.sh
    echo "▶ running Rust test workspace (live against migrated schema)"
    SQLX_OFFLINE=false DATABASE_URL="${db}" \
        cargo test --manifest-path crates/tests/Cargo.toml --workspace --lib {{args}}

# Install the prebuilt cargo-nextest binary (no compile) into CARGO_HOME/bin.
# Required by `just test-shard` / `just test-all-shards`.
install-nextest:
    #!/usr/bin/env bash
    set -euo pipefail
    bin="${CARGO_HOME:-$HOME/.cargo}/bin"
    echo "▶ installing cargo-nextest into ${bin}"
    curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C "${bin}"
    "${bin}/cargo-nextest" nextest --version

# Run one CI shard locally against a fresh, freshly-migrated database.
# Mirrors the CI `test` job exactly: the shard group→crate mapping and the
# nextest invocation come from scripts/test-shard.sh (shared with CI). Each run
# builds the migrate tool first, so a build failure leaves the database intact,
# then drops+recreates the target DB so cross-run pollution can't occur. Override the
# DB with TEST_DATABASE_URL; the default is a disposable `systemprompt_test`,
# whose URL carries no password (PGPASSWORD or ~/.pgpass supplies it).
# Groups: shared infra domain app-runtime app-scheduler app-generator app-oauth-issuance entry-api entry-cli bridge integration-api integration-cli integration-rest-1 integration-rest-2 edge
[positional-arguments]
test-shard GROUP *args:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v cargo-nextest >/dev/null 2>&1 || {
        echo "cargo-nextest not found — run 'just install-nextest' first" >&2
        exit 1
    }
    db="$(bash scripts/test-db.sh --print-url)"
    bash scripts/test-db.sh
    echo "▶ running shard {{GROUP}} (live against migrated schema)"
    SQLX_OFFLINE=false DATABASE_URL="${db}" \
        bash scripts/test-shard.sh "$@"

# Run every CI shard sequentially, each against its own fresh database.
# Bounded compile + run memory per shard (no OOM); same definitions as CI.
test-all-shards:
    #!/usr/bin/env bash
    set -euo pipefail
    for g in $(scripts/test-shard.sh --list); do
        echo "═══ shard: ${g} ═══"
        just test-shard "${g}"
    done

# =============================================================================
# WEBAUTHN
# =============================================================================

# Generate WebAuthn setup token for admin and open registration page
webauthn-admin EMAIL="admin@localhost":
    #!/usr/bin/env bash
    set -e
    echo "🔐 Generating WebAuthn setup token for {{EMAIL}}..."

    # Find the systemprompt binary
    if [ -f "./target/debug/systemprompt" ]; then
        CLI="./target/debug/systemprompt"
    elif [ -f "../systemprompt-template/target/debug/systemprompt" ]; then
        CLI="../systemprompt-template/target/debug/systemprompt"
    elif command -v systemprompt &> /dev/null; then
        CLI="systemprompt"
    else
        echo "❌ systemprompt binary not found. Run 'just build' first."
        exit 1
    fi

    $CLI admin users webauthn generate-setup-token --email "{{EMAIL}}"

# Release worktrees and hooks: `just worktree NAME` makes a detached
# ../core-NAME at origin/next with its own cargo target dirs, which is where
# `scripts/release.sh` runs; `just worktree-rm NAME` removes it once clean.
# `just install-hooks` opts in to an advisory pre-push hook that warns (never
# blocks) on a push to next that fails `format-check` or lands on a red tip.
worktree NAME REF="origin/next":
    #!/usr/bin/env bash
    set -euo pipefail
    git fetch -q origin
    WT="$(cd .. && pwd)/core-{{NAME}}"
    git worktree add --detach "$WT" "{{REF}}"
    bash scripts/worktree-cache.sh "$WT" >&2
    echo "$WT"

# Per-worktree target dirs plus the shared sccache wrapper for a worktree made
# another way (a plain `git worktree add`); see scripts/worktree-cache.sh.
worktree-cache PATH:
    bash scripts/worktree-cache.sh "{{PATH}}"

# Remove a worktree made by `just worktree`; refuses while it has changes.
worktree-rm NAME:
    #!/usr/bin/env bash
    set -euo pipefail
    WT="$(cd .. && pwd)/core-{{NAME}}"
    if [ -n "$(git -C "$WT" status --porcelain)" ]; then
        git -C "$WT" status --short
        echo "error: $WT has modifications; commit or discard them first" >&2; exit 1
    fi
    git worktree remove "$WT"

# Install the advisory pre-push hook (opt-in; no gate runs it).
install-hooks:
    #!/usr/bin/env bash
    set -euo pipefail
    HOOKS="$(git rev-parse --git-common-dir)/hooks"
    cp scripts/pre-push.sh "$HOOKS/pre-push"
    chmod +x "$HOOKS/pre-push"
    echo "installed $HOOKS/pre-push"

# Read the candidate's green push run on next, then the promotion PR proof if one
# is open. Read-only; never dispatches. A run is proof only when its plan job
# reads `Gate plan: full`; an affected-plan run never proves a release.
gate REF="origin/next":
    python3 scripts/release-proof.py gate "{{REF}}"

# Open the release pull request that proves a frozen candidate for protected `main`.
#
# `main` refuses direct pushes, so a PR is the only way in. The commit is frozen
# on the `promote` ref first: a PR headed at `next` would merge whatever `next`
# points at when you merge it, so anything pushed meanwhile would ride along
# ungated. Refuses a SHA whose push run on next is missing, pending or red, or
# did not execute the full plan (`Gate plan: full`).
# This only OPENS the PR — you review and merge it.
promote SHA="":
    #!/usr/bin/env bash
    set -euo pipefail
    REPO=systempromptio/systemprompt-core
    SHA="{{SHA}}"; [ -n "$SHA" ] || SHA=$(git rev-parse origin/next)
    SHA=$(git rev-parse "$SHA")
    git fetch -q origin main
    if git merge-base --is-ancestor "$SHA" origin/main; then
        echo "main already contains ${SHA:0:9} — nothing to promote."; exit 0
    fi
    python3 scripts/release-proof.py pushed "$SHA"
    echo "Release PR will carry ${SHA:0:9} onto main:"
    git log --oneline origin/main.."$SHA" | sed 's/^/    /'
    git push --force origin "$SHA:refs/heads/promote"
    NUM=$(gh pr list -R "$REPO" --base main --head promote --state open --json number --jq '.[0].number // empty')
    if [ -z "$NUM" ]; then
        NUM=$(gh api -X POST "repos/$REPO/pulls" -f title="Release: promote next to main" \
                -f head=promote -f base=main \
                -f body="Frozen at $SHA. The required checks (CI, Quality, Supply Chain) run on this PR." --jq .number)
    fi
    echo
    echo "Opened https://github.com/$REPO/pull/$NUM"
    echo "Review it, then merge when you are ready:  just merge-release $SHA"

# Merge the promotion PR for SHA once its own runs prove it. This is the only
# sanctioned way to merge the promotion PR: the proof's exit status gates the
# merge directly, the merge is pinned to SHA, and the merge commit is re-proven.
merge-release SHA:
    #!/usr/bin/env bash
    set -euo pipefail
    REPO=systempromptio/systemprompt-core
    SHA=$(git rev-parse "{{SHA}}")
    if ! python3 scripts/release-proof.py pr "$SHA"; then
        echo "Promotion proof for ${SHA:0:9} failed; not merging." >&2; exit 1
    fi
    NUM=$(gh pr list -R "$REPO" --base main --head promote --state open --json number,headRefOid \
            --jq "map(select(.headRefOid == \"$SHA\")) | .[0].number // empty")
    [ -n "$NUM" ] || { echo "No open promotion PR at ${SHA:0:9}." >&2; exit 1; }
    gh pr merge "$NUM" --merge --match-head-commit "$SHA" -R "$REPO"
    MERGED=$(gh pr view "$NUM" -R "$REPO" --json mergeCommit --jq .mergeCommit.oid)
    git fetch -q origin main
    [ "$(git rev-parse origin/main)" = "$MERGED" ] || echo "origin/main has moved past the merge $MERGED" >&2
    python3 scripts/release-proof.py merged "$MERGED"
    echo "Merged PR #$NUM as $MERGED. Tag it: git tag vX.Y.Z $MERGED && git push origin vX.Y.Z"

# Publish the tagged release to crates.io, retrying on rate limits, then verify
# every crate on the sparse index. HEAD must be a v* tag on origin/main.
publish-crates:
    scripts/publish-crates.sh

lint-discarded-results *ARGS:
    ./scripts/check-discarded-results.sh {{ARGS}}

# A tracing message is a constant; values are structured fields.
lint-tracing-messages *ARGS:
    ./scripts/lint-tracing-messages.sh {{ARGS}}

# #[async_trait] only for dyn-compatibility, and the trait says so.
lint-async-trait *ARGS:
    ./scripts/lint-async-trait.sh {{ARGS}}

# A literal InstanceId in a test that writes instance-scoped rows is shared by
# every nextest process on the shard database. Part of check-gates.
lint-shared-test-ids *ARGS:
    ./scripts/lint-shared-test-ids.sh {{ARGS}}

# Every task and thread has an owner (BackgroundTasks / OwnedTask); no detached spawns.
lint-owned-tasks *ARGS:
    ./scripts/lint-owned-tasks.sh {{ARGS}}

# Raw body reads carry a bound: no `to_bytes(_, usize::MAX)`, no bare `collect()`.
lint-unbounded-bodies *ARGS:
    ./scripts/lint-unbounded-bodies.sh {{ARGS}}

# serde_json::Value in a signature is a protocol boundary with a `// JSON:` line.
lint-json-value *ARGS:
    ./scripts/lint-json-value.sh {{ARGS}}

# A crate queries only the tables its own schema/*.sql declares (infra may read
# infra; app/entry may read what their gates/lint-table-ownership.allow lists, never write).
lint-table-ownership:
    ./scripts/lint-table-ownership.sh

# Repository SQL reads stored facts, never aggregates the ledger; the baseline
# only shrinks (systemprompt_database::projection).
lint-ledger-reads *ARGS:
    ./scripts/lint-ledger-reads.sh {{ARGS}}

# Profiles are the source of truth; an env read outside the sanctioned boot
# readers (each package's gates/lint-env-vars.allow) is an undocumented kill switch.
lint-env-vars *ARGS:
    ./scripts/lint-env-vars.sh {{ARGS}}

lint-fail-open *ARGS:
    ./scripts/check-fail-open.sh {{ARGS}}

# A `map_err(|_…| …)` on a network or database result that never logs what
# it saw: the closure names the error or logs it.
lint-swallowed-errors *ARGS:
    ./scripts/lint-swallowed-errors.sh {{ARGS}}

# An error turned into a String (`map_err(|e| e.to_string())`,
# `Result<_, String>`, a `Foo(String)` variant built from Display) loses its
# source and classification. Part of check-gates.
# `just lint-stringly-errors --report [PATH...]` prints per-crate counts.
lint-stringly-errors *ARGS:
    ./scripts/lint-stringly-errors.sh {{ARGS}}

# Bridge control flow decides on a host warning's `kind`, never its text.
lint-bridge-typed-warnings *ARGS:
    ./scripts/lint-bridge-typed-warnings.sh {{ARGS}}

# A state field compared against a string literal outside the provider wire codecs.
lint-state-compare *ARGS:
    ./scripts/lint-state-compare.sh {{ARGS}}

# A held call's decision recorded anywhere but the approval decider.
lint-approval-writers *ARGS:
    ./scripts/lint-approval-writers.sh {{ARGS}}

# An identifier converted to text inside a sqlx query macro's bind arguments.
lint-typed-binds *ARGS:
    python3 ./scripts/lint-typed-binds.py {{ARGS}}

# An id-only repository read named from a user-policy handler module.
lint-owner-witness *ARGS:
    python3 ./scripts/lint-owner-witness.py {{ARGS}}
