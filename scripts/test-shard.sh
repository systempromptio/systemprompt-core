#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"

# group → space-separated test-workspace path prefixes (anchored at /tests/ so
# the bridge `integration` crate is not double-matched by /integration/).
group_prefixes() {
  case "$1" in
    shared)      echo "/tests/unit/shared/" ;;
    infra)       echo "/tests/unit/infra/" ;;
    domain)      echo "/tests/unit/domain/ /tests/migrated/tools/ /tests/migrated/session/ /tests/migrated/config/ /tests/migrated/llm/ /tests/migrated/mcp/" ;;
    # The gateway crate sits beside the runtime it is composed into; its unit
    # tests ride this shard rather than adding a CI matrix entry.
    app-runtime)   echo "/tests/unit/app/runtime/ /tests/unit/app/gateway/ /tests/unit/app/gateway-golden/ /tests/unit/entry/gateway/ /tests/common/fixtures/" ;;
    app-scheduler) echo "/tests/unit/app/scheduler/ /tests/unit/app/documents/ /tests/unit/app/issues/ /tests/unit/app/mobile/ /tests/unit/app/harness/ /tests/unit/app/routines/ /tests/unit/app/screens/ /tests/unit/app/theme/" ;;
    app-agent-runs)  echo "/tests/unit/app/agent-runs/ /tests/unit/entry/agent-runs/" ;;
    app-generator) echo "/tests/unit/app/generator/ /tests/unit/entry/content/" ;;
    app-oauth-issuance) echo "/tests/unit/app/oauth-issuance/ /tests/unit/entry/identity/" ;;
    entry-api)     echo "/tests/unit/systemprompt/ /tests/unit/entry/api/ /tests/unit/entry/notifications/ /tests/unit/entry/slack/ /tests/unit/entry/teams/" ;;
    entry-cli)     echo "/tests/unit/entry/cli/ /tests/unit/entry/cloud/ /tests/unit/entry/analytics/ /tests/unit/entry/marketplace/ /tests/unit/entry/files/ /tests/unit/entry/mcp/ /tests/unit/entry/agent/ /tests/unit/entry/brain/ /tests/unit/entry/relay/" ;;
    bridge)        echo "/tests/unit/bridge/" ;;
    # `integration` was one shard of 18 packages and 1684 tests, and at ~21min
    # it was CI's entire critical path while no other shard passed 5min. Split
    # three ways. `cli` and `cloud` stay together: both are pinned to single
    # nextest test-groups (cli-cloud-harness, cloud-checkout-port), so splitting
    # them apart would buy no parallelism.
    integration-api)  echo "/tests/integration/api/" ;;
    integration-cli)  echo "/tests/integration/cli/ /tests/integration/cloud/" ;;
    integration-rest|integration-rest-1|integration-rest-2)
                      echo "/tests/integration/agent/ /tests/integration/analytics/ /tests/integration/config-migrate/ \
                             /tests/integration/content/ /tests/integration/database/ \
                             /tests/integration/events/ /tests/integration/extension/ \
                             /tests/integration/facade-macros/ \
                             /tests/integration/files/ /tests/integration/gateway/ /tests/integration/messaging-entry/ \
                             /tests/integration/generator/ /tests/integration/mcp/ \
                             /tests/integration/brain/ /tests/integration/notifications/ \
                             /tests/integration/oauth/ /tests/integration/runtime/ \
                             /tests/integration/security/ /tests/integration/scheduler/ \
                             /tests/integration/users/" ;;
    edge)          echo "/tests/concurrency/ /tests/property/ /tests/contract/ /tests/scripted-instance/ /tests/scripted-instance-tests/ /tests/client-state-tests/ /tests/extension-seams-tests/ /tests/client-phone-tests/ /tests/mobile-feature-tests/ /tests/golden/runner/ /tests/parity/compare/" ;;
    *) echo "unknown shard group: $1" >&2; exit 2 ;;
  esac
}
SHARD_GROUPS="shared infra domain app-runtime app-scheduler app-agent-runs app-generator app-oauth-issuance entry-api entry-cli bridge integration-api integration-cli integration-rest-1 integration-rest-2 edge"


# archive set → the shard groups compiled into one nextest archive. CI builds
# the sets in parallel and a shard downloads only the set that holds it.
archive_set_groups() {
  case "$1" in
    unit)        echo "shared infra domain" ;;
    app)         echo "app-runtime app-scheduler app-agent-runs app-generator app-oauth-issuance entry-api entry-cli" ;;
    bridge)      echo "bridge" ;;
    integration) echo "integration-api integration-cli integration-rest-1 integration-rest-2 edge" ;;
    *) echo "unknown archive set: $1" >&2; exit 2 ;;
  esac
}
ARCHIVE_SETS="unit app bridge integration"
archive_set_of() {
  local found="" set g
  for set in $ARCHIVE_SETS; do
    for g in $(archive_set_groups "$set"); do
      [ "$g" = "$1" ] && found="$found $set"
    done
  done
  [ "$(echo $found | wc -w)" -eq 1 ] || { echo "shard group $1 is in ${found:-no} archive set; it must be in exactly one" >&2; exit 2; }
  echo $found
}

[ "${1:-}" = "--list" ] && { echo $SHARD_GROUPS; exit 0; }
[ "${1:-}" = "--list-archive-sets" ] && { echo $ARCHIVE_SETS; exit 0; }
[ "${1:-}" = "--archive-set-of" ] && { archive_set_of "${2:?usage: test-shard.sh --archive-set-of <group>}"; exit 0; }

PACKAGE_JSON=$(cargo metadata --no-deps --format-version 1 --manifest-path crates/tests/Cargo.toml)
# Packages whose manifest sits under any of the given prefixes, one per line.
packages_under() {
  printf '%s' "$PACKAGE_JSON" | jq -r --arg ps "$1" '
      ($ps | split(" ") | map(select(length > 0))) as $prefixes
      | .packages[] | .manifest_path as $m
      | select($prefixes | any(. as $p | $m | contains($p)))
      | .name'
}

# Test crates that no shard group's prefixes reach, one per line.
unsharded() {
  local prefixes="" g
  for g in $SHARD_GROUPS; do prefixes="$prefixes $(group_prefixes "$g")"; done
  comm -23 \
    <(printf '%s' "$PACKAGE_JSON" | jq -r '.packages[] | select(.manifest_path | contains("/tests/common/") | not) | .name' | sort -u) \
    <(packages_under "$prefixes" | sort -u)
}

# `--check` refuses a test crate that no shard group runs, without building
# anything: the source-gate form of the archive's own refusal.
if [ "${1:-}" = "--check" ]; then
  UNSHARDED=$(unsharded)
  test -z "$UNSHARDED" || { echo "test crates in no shard group (their tests never run):" >&2; echo "$UNSHARDED" >&2; exit 1; }
  echo "test-shard: every test crate is in a shard group"
  exit 0
fi

# `--archive FILE` builds every shard's test binaries once into a nextest
# archive; `--archive FILE --set NAME` builds one archive set's. A shard then
# runs from it with NEXTEST_ARCHIVE_FILE=FILE, selecting its packages with the
# same filter it would otherwise compile. Either form refuses a test crate
# that no shard group runs and a shard group that no single set holds.
if [ "${1:-}" = "--archive" ]; then
  archive="${2:?usage: test-shard.sh --archive <file> [--set <name>] [extra nextest args]}"; shift 2
  archive_groups="$SHARD_GROUPS"
  if [ "${1:-}" = "--set" ]; then
    archive_groups="$(archive_set_groups "${2:?--set needs an archive set name}")"; shift 2
  fi
  for g in $SHARD_GROUPS; do archive_set_of "$g" >/dev/null; done
  all_prefixes=""
  for g in $SHARD_GROUPS; do all_prefixes="$all_prefixes $(group_prefixes "$g")"; done
  archive_prefixes=""
  for g in $archive_groups; do archive_prefixes="$archive_prefixes $(group_prefixes "$g")"; done
  ALL_PKGS=$(packages_under "$archive_prefixes" | sort -u | sed 's/^/-p /' | tr '\n' ' ')
  test -n "$ALL_PKGS" || { echo "no packages matched any shard group" >&2; exit 1; }
  UNSHARDED=$(unsharded)
  test -z "$UNSHARDED" || { echo "test crates in no shard group (their tests never run):" >&2; echo "$UNSHARDED" >&2; exit 1; }
  cargo nextest archive --manifest-path crates/tests/Cargo.toml \
    --lib --tests $ALL_PKGS --archive-file "$archive" "$@"
  exit 0
fi

group="${1:?usage: test-shard.sh <group|--list|--archive FILE> [extra nextest args]}"; shift || true

# integration-rest is still the widest group after the three-way split, so the
# two CI shards run the same package set under complementary nextest partitions.
PARTITION=()
case "$group" in
  integration-rest-1) PARTITION=(--partition count:1/2) ;;
  integration-rest-2) PARTITION=(--partition count:2/2) ;;
esac

prefixes="$(group_prefixes "$group")"
SHARD_PKGS=$(packages_under "$prefixes")
PKGS=$(printf '%s\n' "$SHARD_PKGS" | sed '/^$/d; s/^/-p /' | tr '\n' ' ')
PACKAGE_FILTER=$(printf '%s\n' "$SHARD_PKGS" | sed '/^$/d; s/.*/package(=&)/' | paste -sd'|' | sed 's/|/ | /g')
test -n "$PKGS" || { echo "no packages matched group $group" >&2; exit 1; }
echo "shard $group: $PKGS"

# The entry-cli and integration shards spawn the real `systemprompt` binary;
# prebuild it once so subprocess fixtures never pay for (or time out on) a
# cold `cargo build` inside a running test. CI hands in a binary built once by
# the `test-tools` job via SYSTEMPROMPT_BIN; when it is set (and exists) the
# build is skipped.
if [ -n "${SYSTEMPROMPT_BIN:-}" ]; then
  test -x "$SYSTEMPROMPT_BIN" || { echo "SYSTEMPROMPT_BIN=$SYSTEMPROMPT_BIN is not executable" >&2; exit 1; }
  echo "==> Using prebuilt systemprompt binary: $SYSTEMPROMPT_BIN"
fi
case "$group" in
  bridge)
    if [ -n "${SP_BRIDGE_BIN:-}" ]; then
      test -x "$SP_BRIDGE_BIN" || { echo "SP_BRIDGE_BIN=$SP_BRIDGE_BIN is not executable" >&2; exit 1; }
      echo "==> Using prebuilt bridge binary: $SP_BRIDGE_BIN"
    else
      echo "==> Prebuilding bridge binary for subprocess tests"
      cargo build --manifest-path bin/bridge/Cargo.toml --bin systemprompt-bridge
      bridge_target_dir=$(cargo metadata --manifest-path bin/bridge/Cargo.toml --no-deps --format-version 1 | jq -r .target_directory)
      export SP_BRIDGE_BIN="$bridge_target_dir/debug/systemprompt-bridge"
    fi
    ;;
  entry-cli|integration-api|integration-cli|integration-rest*)
    if [ -z "${SYSTEMPROMPT_BIN:-}" ]; then
      echo "==> Prebuilding systemprompt binary for subprocess tests"
      cargo build -p systemprompt --bin systemprompt --features reference
      root_target_dir=$(cargo metadata --no-deps --format-version 1 | jq -r .target_directory)
      export SYSTEMPROMPT_BIN="$root_target_dir/debug/systemprompt"
    fi
    ;;
esac

# The confined and golden sandboxed tests skip where the machine has no
# sandbox backend unless SYSTEMPROMPT_SANDBOX_REQUIRED=1, which turns a
# missing backend into a failure. CI always requires it (it lifts the AppArmor
# user-namespace restriction before the shards run), so there a missing
# backend fails rather than skips. Elsewhere the backend is probed once
# (unprivileged user namespaces and Landlock) and required only where it is
# there; a host without it skips those tests and says why.
sandbox_backend_missing() {
  [ "$(uname -s)" = "Linux" ] || { echo "not Linux"; return 0; }
  if ! unshare --user --map-current-user --net true 2>/dev/null; then
    echo "unprivileged user namespaces are refused (on Ubuntu: sysctl kernel.apparmor_restrict_unprivileged_userns=0)"
    return 0
  fi
  if ! python3 -c 'import ctypes,sys; sys.exit(0 if ctypes.CDLL(None).syscall(444, None, 0, 1) >= 1 else 1)' 2>/dev/null; then
    echo "Landlock is not enabled in this kernel"
    return 0
  fi
  return 1
}
if [ -z "${SYSTEMPROMPT_SANDBOX_REQUIRED:-}" ]; then
  if [ -n "${CI:-}" ]; then
    export SYSTEMPROMPT_SANDBOX_REQUIRED=1
  elif reason="$(sandbox_backend_missing)"; then
    echo "==> sandbox backend unavailable here: $reason; the confined and golden sandboxed tests skip" >&2
  else
    export SYSTEMPROMPT_SANDBOX_REQUIRED=1
  fi
fi

# Scale to the host but keep the old ceiling: each test opens its own pool of up
# to 8 connections (crates/tests/common/fixtures/src/db.rs) against a server
# whose max_connections is 100, so parallelism above 8 exhausts the budget.
cores="$(nproc 2>/dev/null || echo 4)"
threads="${TEST_THREADS:-$(( cores < 8 ? cores : 8 ))}"

# `--lib` alone skips every `tests/*.rs` integration binary (integration-cli's
# subprocess suites, entry-cli's
# plugin_validation_inventory), so every shard runs `--tests` too. Coverage
# passes target kinds of its own, so target flags are deduplicated before
# invoking nextest.
targets=(--lib --tests)
nextest_args=()
while [ "$#" -gt 0 ]; do
  arg="$1"
  shift
  case "$arg" in
    --) nextest_args+=("--" "$@"); break ;;
    --lib|--bins|--tests|--examples|--benches)
      if [[ " ${targets[*]} " != *" $arg "* ]]; then
        targets+=("$arg")
      fi
      ;;
    *) nextest_args+=("$arg") ;;
  esac
done

# Prebuilt binaries — coverage's reused build metadata or CI's nextest archive —
# are selected by the shard's package filter instead of cargo target flags.
prebuilt=()
if [ -n "${NEXTEST_ARCHIVE_FILE:-}" ]; then
  test -f "$NEXTEST_ARCHIVE_FILE" || { echo "NEXTEST_ARCHIVE_FILE=$NEXTEST_ARCHIVE_FILE is missing" >&2; exit 2; }
  prebuilt=(--archive-file "$NEXTEST_ARCHIVE_FILE" --workspace-remap "$ROOT/crates/tests" --config-file "$ROOT/crates/tests/.config/nextest.toml")
  default_profile=default
elif [ -n "${COVERAGE_BINARIES_METADATA:-}" ] || [ -n "${COVERAGE_CARGO_METADATA:-}" ]; then
  test -n "${COVERAGE_BINARIES_METADATA:-}" && test -n "${COVERAGE_CARGO_METADATA:-}" || {
    echo "coverage metadata reuse requires both metadata paths" >&2
    exit 2
  }
  test -f "$COVERAGE_BINARIES_METADATA" && test -f "$COVERAGE_CARGO_METADATA" || {
    echo "coverage metadata reuse files are missing" >&2
    exit 2
  }
  prebuilt=(--binaries-metadata "$COVERAGE_BINARIES_METADATA" --cargo-metadata "$COVERAGE_CARGO_METADATA")
  default_profile=coverage
fi

if [ "${#prebuilt[@]}" -gt 0 ]; then
  reuse_filter="$PACKAGE_FILTER"
  reuse_args=()
  for ((index = 0; index < ${#nextest_args[@]}; index++)); do
    arg="${nextest_args[index]}"
    if [[ "$arg" == "--" ]]; then
      reuse_args+=("${nextest_args[@]:index}")
      break
    elif [[ "$arg" == "-E" || "$arg" == "--filterset" || "$arg" == "--filter-expr" ]]; then
      index=$((index + 1))
      test "$index" -lt "${#nextest_args[@]}"
      reuse_filter="($reuse_filter) & (${nextest_args[index]})"
    else
      reuse_args+=("$arg")
    fi
  done
  cargo nextest run --profile "${NEXTEST_PROFILE:-$default_profile}" \
    "${prebuilt[@]}" \
    -E "$reuse_filter" "${PARTITION[@]}" --test-threads "$threads" \
    "${reuse_args[@]}"
else
  cargo nextest run --profile "${NEXTEST_PROFILE:-default}" \
    --manifest-path crates/tests/Cargo.toml \
    "${targets[@]}" $PKGS "${PARTITION[@]}" --test-threads "$threads" \
    "${nextest_args[@]}"
fi
