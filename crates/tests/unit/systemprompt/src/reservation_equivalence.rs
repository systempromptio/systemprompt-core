//! Reservation and route-authorisation equivalence: the projection of the
//! reference composition equals the committed fixtures row for row, with no
//! expected-delta table.
//!
//! `fixtures/baseline/reservations.tsv` holds one row per reserved path of
//! the admission handoff's reservation table, privileged shape, reserved CLI
//! path, built-in gateway prefix, sealed conferral row, provided-value
//! condition binding, core-only type (type with module paths dropped, and its
//! one provider), install conferral row, and conferral an admitted member
//! provides (row, provider, holder, value type with module paths dropped); a
//! host-seeded row's value type is `host-seed`.
//! `fixtures/baseline/route_table.tsv` holds one row per served (method,
//! path): owner, group, allowed caller types, handler verifier, public or
//! not, context, rate scope (`shared:<scope>` for a shared rate scope),
//! budget and bearer window, body limit, extra
//! (token gate, layers, mount conditions and the route's step-up) and source.
//! A row whose source is `admitted` is projected from the admitted route sets
//! and gateway routes. A row whose source is `hand:<file:line>` is mounted by
//! the API server outside admission and is carried as read from that mount;
//! once a route with its (method, path) is admitted, the admitted row must
//! equal it in every cell but the source, and the owner where
//! `probe::OWNER_MOVES` gives the hand row's path to the member that serves it.
//! The admitted extra cell is what the set selects: its token gate, its
//! protection layers, `rate-at-router` when it selects a subject rate (its
//! handlers charge the limiter themselves), its mount conditions and the
//! route's own step-up; its body cell names a named body limit and its rate
//! cells read `-` for an unthrottled route, or, when the set selects a
//! subject rate, the subject rate's label beside a `-` budget.
//!
//! A fixture row changes only for a stated reason. A privileged-shape row may
//! be added by the lane that converts its routes to a member route set: the
//! new row equals the hand rows of its base cell for cell (group, allowed
//! caller types, verifier, public, context, rate scope, budget, bearer window
//! and body) and, where the base is shared with routes of another shape, is
//! pinned to the converted routes. No other added shape row is accepted.
//!
//! With each member the composition lets be disabled turned off (with the
//! members that depend on it), the projection equals the full composition's
//! less the disabled members' own routes and provided conferrals: every
//! reserved path, shape, CLI path, prefix and sealed row stays. A route
//! mounted only beside the token revocation store goes exactly when the
//! store's core-only provider is disabled or withheld, and stays otherwise.
//!
//! Regeneration: on a mismatch the failure prints both differences and then
//! the corrected fixture between `----- BEGIN <file> -----` and
//! `----- END <file> -----`; the block replaces the file as it stands.

use std::any::TypeId;
use std::collections::BTreeSet;

use systemprompt::{CompositionError, reference};
use systemprompt_extension::admitted::{AbsentDependency, MemberWithheld};
use systemprompt_extension::reserved::{BUILTIN_GATEWAY_PREFIXES, INSTALL_CONFERRALS};
use systemprompt_extension::router::{
    BaseRef, BodyLimit, GatewayPath, RouteCondition, RouteDef, RouteLimits, RouteSet, SubjectRate,
    TokenGateDecl, full_path,
};
use systemprompt_extension::{Admitted, AuthzPolicy, ContextKind, RateBudget};
use systemprompt_models::auth::{DynTokenRevocations, UserType};

use crate::probe::{moved_owner, profile};

const RESERVATIONS: &str = include_str!("../fixtures/baseline/reservations.tsv");
const ROUTE_TABLE: &str = include_str!("../fixtures/baseline/route_table.tsv");
const RESERVATIONS_FILE: &str = "reservations.tsv";
const ROUTE_TABLE_FILE: &str = "route_table.tsv";
const ADMITTED: &str = "admitted";
const HOST_SEED: &str = "host-seed";
const OPT_IN: [&str; 2] = ["slack", "teams"];

fn dash(value: String) -> String {
    if value.is_empty() {
        "-".to_owned()
    } else {
        value
    }
}

fn short_type(name: &str) -> String {
    let mut out = String::new();
    let mut ident = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() || c == '_' {
            ident.push(c);
        } else if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            ident.clear();
        } else {
            out.push_str(&ident);
            ident.clear();
            out.push(c);
        }
    }
    out.push_str(&ident);
    out
}

fn limit_cells(limits: RouteLimits, subject: Option<SubjectRate>) -> String {
    let (scope, budget) = if limits.rate.budget == RateBudget::Unthrottled {
        (
            subject.map_or("-", SubjectRate::label).to_owned(),
            "-".to_owned(),
        )
    } else {
        (
            limits
                .rate
                .shared_scope
                .map_or(limits.rate.scope, |shared| shared.label())
                .to_owned(),
            format!("{:?}", limits.rate.budget),
        )
    };
    let bearer = if limits.rate.bearer_window {
        "bearer"
    } else {
        "-"
    };
    let body = match limits.body {
        BodyLimit::Named(limit) => limit.label().to_owned(),
        BodyLimit::Default | BodyLimit::Agent | BodyLimit::Bytes(_) => format!("{:?}", limits.body),
    };
    format!("{scope}\t{budget}\t{bearer}\t{body}")
}

fn spec_cells(
    policy: AuthzPolicy,
    context: ContextKind,
    limits: RouteLimits,
    subject: Option<SubjectRate>,
) -> String {
    let mut allowed: Vec<String> = policy.allowed().iter().map(|t| format!("{t:?}")).collect();
    allowed.sort();
    let verifier = policy
        .handler_verifier()
        .map_or_else(|| "-".to_owned(), |verifier| format!("{verifier:?}"));
    let public = if policy.permits(UserType::Anon) {
        "public"
    } else {
        "-"
    };
    format!(
        "{}\t{verifier}\t{public}\t{context:?}\t{}",
        dash(allowed.join(",")),
        limit_cells(limits, subject),
    )
}

fn extra_cell(set: &RouteSet, def: &RouteDef) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.extend(set.token_gate().map(TokenGateDecl::label));
    parts.extend(set.layers().iter().map(|layer| format!("layer:{layer:?}")));
    if set.subject_rate().is_some() {
        parts.push("rate-at-router".to_owned());
    }
    let conditions: Vec<&str> = set.conditions().iter().map(|c| c.label()).collect();
    if !conditions.is_empty() {
        parts.push(conditions.join("&"));
    }
    parts.extend(set.step_up(def).map(|step_up| step_up.label().to_owned()));
    dash(parts.join(";"))
}

fn route_cells(set: &RouteSet, def: &RouteDef) -> String {
    let spec = def.spec;
    let Some(gate) = set.token_gate() else {
        return format!(
            "{}\t{}",
            spec_cells(spec.policy, spec.context, spec.limits, set.subject_rate()),
            extra_cell(set, def)
        );
    };
    let mut allowed: Vec<String> = TokenGateDecl::policy()
        .allowed()
        .iter()
        .map(|t| format!("{t:?}"))
        .collect();
    allowed.sort();
    let verifier = spec
        .policy
        .handler_verifier()
        .map_or_else(|| "-".to_owned(), |verifier| format!("{verifier:?}"));
    format!(
        "{}\t{verifier}\t-\t{:?}>{:?}\t{}\t{}",
        dash(allowed.join(",")),
        spec.context,
        gate.context,
        limit_cells(spec.limits, set.subject_rate()),
        extra_cell(set, def),
    )
}

fn static_reservations(admitted: &Admitted) -> BTreeSet<String> {
    let table = admitted.reservations();
    let mut rows = BTreeSet::new();
    for reserved in table.paths() {
        rows.insert(format!(
            "path\t{}\t{}\t{:?}",
            reserved.owner, reserved.path, reserved.reach
        ));
    }
    for entry in table.shapes() {
        let routes = entry.routes.map_or_else(
            || "-".to_owned(),
            |routes| {
                routes
                    .iter()
                    .map(|(method, path)| format!("{method} {path}"))
                    .collect::<Vec<_>>()
                    .join(",")
            },
        );
        rows.insert(format!(
            "shape\t{}\t{}\t{:?}\t{:?}\t{:?}\t{}\t{routes}",
            entry.owner,
            entry.base.path(),
            entry.base,
            entry.group,
            entry.allowance,
            spec_cells(
                entry.shape.policy,
                entry.shape.context,
                entry.shape.limits,
                None
            ),
        ));
    }
    for cli in table.cli() {
        rows.insert(format!(
            "cli\t{}\t{}\t{:?}\t{:?}",
            cli.owner,
            cli.path.join(" "),
            cli.grants,
            cli.claims
        ));
    }
    for prefix in BUILTIN_GATEWAY_PREFIXES {
        rows.insert(format!(
            "gateway-prefix\t{}\t{prefix}",
            table.gateway_prefix_owner(prefix).unwrap_or("-")
        ));
    }
    for sealed in table.conferrals() {
        rows.insert(format!(
            "sealed-row\t{}\t{}\t{}",
            sealed.row, sealed.provider, sealed.holder
        ));
        if sealed.provider == "kernel" {
            rows.insert(format!(
                "conferral\t{}\tkernel\t{}\t{HOST_SEED}",
                sealed.row, sealed.holder
            ));
        }
    }
    for binding in table.condition_rows() {
        rows.insert(format!(
            "condition-row\t{}\t{}",
            binding.value.label(),
            binding.row
        ));
    }
    for row in table.core_only() {
        rows.insert(format!(
            "core-only\t{}\t{}",
            short_type((row.type_name)()),
            row.provider
        ));
    }
    for install in INSTALL_CONFERRALS {
        rows.insert(format!(
            "install-conferral\t{}\t{}\t{}",
            install.name(),
            table.install_provider(*install).unwrap_or("-"),
            short_type(install.issuer_type_name())
        ));
    }
    rows
}

fn provided_conferrals(admitted: &Admitted) -> BTreeSet<String> {
    let table = admitted.reservations();
    admitted
        .built()
        .members()
        .flat_map(|member| {
            member.sink.provides().iter().filter_map(move |entry| {
                entry.conferral().map(|row| {
                    format!(
                        "conferral\t{}\t{}\t{}\t{}",
                        row.as_str(),
                        member.owner.as_str(),
                        table.holder_of(row).unwrap_or("-"),
                        short_type(entry.type_name())
                    )
                })
            })
        })
        .collect()
}

fn reservations(admitted: &Admitted) -> BTreeSet<String> {
    let mut rows = static_reservations(admitted);
    rows.extend(provided_conferrals(admitted));
    rows
}

fn admitted_routes(admitted: &Admitted) -> BTreeSet<String> {
    let sets = admitted.routes().iter().flat_map(|route| {
        let base = route.set.base();
        let group = route.set.group();
        route.set.defs().iter().map(move |def| {
            format!(
                "{}\t{}\t{}\t{group:?}\t{}\t{ADMITTED}",
                def.method,
                full_path(base, def.path.as_str()),
                route.owner.as_str(),
                route_cells(&route.set, def),
            )
        })
    });
    let gateway = admitted.gateway_routes().iter().flat_map(|gateway| {
        let group = gateway.decl.router.group();
        gateway.decl.router.defs().iter().map(move |def| {
            format!(
                "{}\t{}\t{}\t{group:?}\t{}\t{ADMITTED}",
                def.method,
                full_path(
                    BaseRef::Gateway(GatewayPath::OwnPrefixes),
                    def.path.as_str()
                ),
                gateway.owner.as_str(),
                route_cells(&gateway.decl.router, def),
            )
        })
    });
    sets.chain(gateway).collect()
}

fn rows_of(fixture: &str) -> Vec<&str> {
    fixture
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn header_of(fixture: &str) -> String {
    fixture
        .lines()
        .filter(|line| line.starts_with('#'))
        .fold(String::new(), |mut out, line| {
            out.push_str(line);
            out.push('\n');
            out
        })
}

fn lines_of<'a>(rows: impl IntoIterator<Item = &'a String>) -> String {
    rows.into_iter().fold(String::new(), |mut out, row| {
        out.push_str(row);
        out.push('\n');
        out
    })
}

fn indented<'a>(rows: impl IntoIterator<Item = &'a String>) -> String {
    rows.into_iter().fold(String::new(), |mut out, row| {
        out.push_str("  ");
        out.push_str(row);
        out.push('\n');
        out
    })
}

fn column(row: &str, index: usize) -> &str {
    row.split('\t').nth(index).unwrap_or("")
}

fn route_key(row: &str) -> (&str, &str) {
    (column(row, 0), column(row, 1))
}

fn without_source(row: &str) -> &str {
    row.rsplit_once('\t').map_or(row, |(cells, _)| cells)
}

fn source(row: &str) -> &str {
    row.rsplit_once('\t').map_or("", |(_, source)| source)
}

fn as_admitted(row: &str) -> String {
    let mut cells: Vec<&str> = without_source(row).split('\t').collect();
    if let Some(member) = moved_owner(column(row, 1))
        && source(row) != ADMITTED
        && column(row, 2) == "kernel"
        && let Some(owner) = cells.get_mut(2)
    {
        *owner = member;
    }
    format!("{}\t{ADMITTED}", cells.join("\t"))
}

fn carried() -> BTreeSet<&'static str> {
    reference()
        .member_ids()
        .into_iter()
        .filter(|id| OPT_IN.contains(id))
        .collect()
}

fn in_shape(owner: &str, carried: &BTreeSet<&str>) -> bool {
    !OPT_IN.contains(&owner) || carried.contains(owner)
}

fn report(
    what: &str,
    file: &str,
    expected: &BTreeSet<String>,
    actual: &BTreeSet<String>,
    corrected: &str,
) -> Option<String> {
    if expected == actual {
        return None;
    }
    let only_fixture: Vec<&String> = expected.difference(actual).collect();
    let only_build: Vec<&String> = actual.difference(expected).collect();
    Some(format!(
        "{what} differs from the fixture.\nonly in the fixture ({}):\n{}\nonly in this build \
         ({}):\n{}\nthe corrected fixture follows; it replaces \
         crates/tests/unit/systemprompt/fixtures/baseline/{file}:\n----- BEGIN {file} \
         -----\n{corrected}----- END {file} -----",
        only_fixture.len(),
        indented(only_fixture),
        only_build.len(),
        indented(only_build),
    ))
}

fn reservation_mismatch(admitted: &Admitted, carried: &BTreeSet<&str>) -> Option<String> {
    let actual = reservations(admitted);
    let expected: BTreeSet<String> = rows_of(RESERVATIONS)
        .into_iter()
        .filter(|row| column(row, 0) != "shape" || in_shape(column(row, 1), carried))
        .map(str::to_owned)
        .collect();
    let mut corrected: BTreeSet<String> = actual.clone();
    corrected.extend(
        rows_of(RESERVATIONS)
            .into_iter()
            .filter(|row| column(row, 0) == "shape" && !in_shape(column(row, 1), carried))
            .map(str::to_owned),
    );
    let body = lines_of(&corrected);
    report(
        "the reservations",
        RESERVATIONS_FILE,
        &expected,
        &actual,
        &format!("{}{body}", header_of(RESERVATIONS)),
    )
}

fn route_mismatch(admitted: &Admitted, carried: &BTreeSet<&str>) -> Option<String> {
    let live = admitted_routes(admitted);
    let live_keys: BTreeSet<(&str, &str)> = live.iter().map(|row| route_key(row)).collect();
    let fixture = rows_of(ROUTE_TABLE);
    let expected: BTreeSet<String> = fixture
        .iter()
        .copied()
        .filter(|row| in_shape(column(row, 2), carried))
        .filter(|row| source(row) == ADMITTED || live_keys.contains(&route_key(row)))
        .map(as_admitted)
        .collect();
    let mut corrected: BTreeSet<String> = live.clone();
    corrected.extend(
        fixture
            .iter()
            .copied()
            .filter(|row| {
                let hand = source(row) != ADMITTED && !live_keys.contains(&route_key(row));
                let elsewhere = source(row) == ADMITTED && !in_shape(column(row, 2), carried);
                hand || elsewhere
            })
            .map(str::to_owned),
    );
    let body = lines_of(&corrected);
    report(
        "the route table",
        ROUTE_TABLE_FILE,
        &expected,
        &live,
        &format!("{}{body}", header_of(ROUTE_TABLE)),
    )
}

fn admit(disabled: &[String]) -> Result<Admitted, CompositionError> {
    let ids: Vec<&str> = disabled.iter().map(String::as_str).collect();
    reference().build(&profile(&ids))
}

fn with_dependants(id: &str) -> Result<Vec<String>, CompositionError> {
    let mut disabled = vec![id.to_owned()];
    loop {
        match admit(&disabled) {
            Err(
                CompositionError::DisabledDependency { owner, .. }
                | CompositionError::WithheldDependency { owner, .. },
            ) if !disabled.iter().any(|held| held == owner.as_str()) => {
                disabled.push(owner.as_str().to_owned());
            },
            Err(CompositionError::BearerRoutesWithoutOauth { members })
                if members
                    .iter()
                    .any(|dependant| !disabled.iter().any(|held| held == dependant.as_str())) =>
            {
                for dependant in members {
                    if !disabled.iter().any(|held| held == dependant.as_str()) {
                        disabled.push(dependant.as_str().to_owned());
                    }
                }
            },
            Err(error) => return Err(error),
            Ok(_) => return Ok(disabled),
        }
    }
}

#[test]
fn the_fixtures_are_sorted_and_unique() {
    for (file, fixture) in [
        (RESERVATIONS_FILE, RESERVATIONS),
        (ROUTE_TABLE_FILE, ROUTE_TABLE),
    ] {
        let rows = rows_of(fixture);
        let sorted: BTreeSet<&str> = rows.iter().copied().collect();
        assert_eq!(
            rows,
            sorted.into_iter().collect::<Vec<_>>(),
            "{file} is sorted with one row per item"
        );
    }
}

#[test]
fn every_route_row_names_its_policy_and_verifier() {
    for row in rows_of(ROUTE_TABLE) {
        let cells: Vec<&str> = row.split('\t').collect();
        assert_eq!(cells.len(), 14, "{row}");
        assert!(
            cells[4] != "-" || cells[5] != "-",
            "a route admits a caller type or names a verifier: {row}"
        );
        assert!(
            cells[13] == ADMITTED || cells[13].starts_with("hand:"),
            "{row}"
        );
    }
}

#[test]
fn the_reference_composition_projects_the_fixtures() {
    let admitted = admit(&[]).expect("the reference composition admits");
    let carried = carried();
    let failures: Vec<String> = [
        reservation_mismatch(&admitted, &carried),
        route_mismatch(&admitted, &carried),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

const CORE_ROWS_SERVED_BY_A_MEMBER: &[(&str, &str)] = &[("relay-http", "relay")];

fn revocation_provider(admitted: &Admitted) -> &'static str {
    admitted
        .reservations()
        .core_only()
        .find(|row| row.type_id == TypeId::of::<DynTokenRevocations>())
        .map(|row| row.provider)
        .expect("the reservation table names the token revocation store's one provider")
}

fn needs_revocations(row: &str) -> bool {
    column(row, 12)
        .split(';')
        .flat_map(|part| part.split('&'))
        .any(|condition| condition == RouteCondition::TokenRevocations.label())
}

fn removal_mismatch(full: &Admitted, admitted: &Admitted, disabled: &[String]) -> Option<String> {
    let held = |owner: &str| {
        disabled.iter().any(|id| {
            id == owner
                || CORE_ROWS_SERVED_BY_A_MEMBER
                    .iter()
                    .any(|(row, member)| *row == owner && *member == id.as_str())
        })
    };
    let reserved_expected: BTreeSet<String> = reservations(full)
        .into_iter()
        .filter(|row| column(row, 0) != "conferral" || !held(column(row, 2)))
        .collect();
    let revocations_gone = held(revocation_provider(full));
    let routes_expected: BTreeSet<String> = admitted_routes(full)
        .into_iter()
        .filter(|row| !held(column(row, 2)))
        .filter(|row| !(revocations_gone && needs_revocations(row)))
        .collect();
    let mut differences = String::new();
    for (what, expected, actual) in [
        ("reservations", reserved_expected, reservations(admitted)),
        ("routes", routes_expected, admitted_routes(admitted)),
    ] {
        if expected != actual {
            differences.push_str(&format!(
                "{what} lost beyond the disabled members' own rows:\n{}{what} gained:\n{}",
                indented(expected.difference(&actual)),
                indented(actual.difference(&expected)),
            ));
        }
    }
    (!differences.is_empty()).then_some(differences)
}

fn withheld_with_disabled(
    admitted: &Admitted,
    mut gone: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut pending: Vec<&MemberWithheld> = admitted.withheld().iter().collect();
    loop {
        let before = pending.len();
        pending.retain(|withheld| {
            let follows = matches!(
                withheld.because,
                AbsentDependency::Disabled | AbsentDependency::Withheld
            ) && gone.iter().any(|id| id == withheld.dependency.as_str());
            if follows {
                gone.push(withheld.owner.as_str().to_owned());
            }
            !follows
        });
        if pending.is_empty() {
            return Ok(gone);
        }
        if pending.len() == before {
            return Err(format!(
                "members withheld for a reason other than requiring a disabled member: {pending:?}"
            ));
        }
    }
}

#[test]
fn each_disableable_member_removes_only_its_own_rows() {
    let full = admit(&[]).expect("the reference composition admits");
    let mut exercised = 0usize;
    let mut failures = Vec::new();
    for id in reference().member_ids() {
        let disabled = match with_dependants(id) {
            Err(CompositionError::RequiredDisabled(_)) => continue,
            Err(error) => {
                failures.push(format!("{id}: refused at admission: {error}"));
                continue;
            },
            Ok(disabled) => disabled,
        };
        let admitted = match admit(&disabled) {
            Ok(admitted) => admitted,
            Err(error) => {
                failures.push(format!("{id} ({disabled:?}): {error}"));
                continue;
            },
        };
        exercised += 1;
        let gone = match withheld_with_disabled(&admitted, disabled.clone()) {
            Ok(gone) => gone,
            Err(stray) => {
                failures.push(format!("with {disabled:?} disabled: {stray}"));
                continue;
            },
        };
        if let Some(mismatch) = removal_mismatch(&full, &admitted, &gone) {
            failures.push(format!("with {disabled:?} disabled: {mismatch}"));
        }
    }
    assert!(exercised > 0, "at least one optional member is exercised");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
