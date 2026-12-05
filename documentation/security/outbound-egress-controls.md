# Outbound Egress Controls

How systemprompt-core decides whether an outbound HTTP request may be made, and what a deployment still has to provide. This complements the SSRF row of the [threat model](threat-model.md) with the mechanism itself.

## 1. Why two layers

A URL string carries a scheme and a host, but not an address. `https://169.254.169.254/` names a link-local address and can be refused on sight; `https://metadata.example.com/` names nothing until DNS answers, and the answer may be `169.254.169.254`. A single parse-time check therefore cannot be the enforcement point. Core applies two layers with deliberately different reach.

### 1.1 Parse-time guard

`validate_outbound_url` and `validate_outbound_url_with_trust` in `crates/shared/models/src/net/mod.rs` run before a request is built. They refuse:

- any scheme other than `https`, or `http` to a non-loopback host that is not an explicitly trusted host;
- a URL with no host;
- a literal IP address in a blocked range: RFC 1918, loopback, link-local `169.254.0.0/16`, carrier-grade NAT `100.64.0.0/10`, unspecified and broadcast, IPv6 loopback and unspecified, `fe80::/10`, `fc00::/7`, and IPv4-mapped IPv6 forms of all of the above.

A public-looking hostname passes this layer by design. It is a pre-filter.

### 1.2 Connect-time guard

`GuardedClient` in `crates/shared/client/src/guarded/` builds a `reqwest` client with two additions:

- a DNS resolver that filters every address a name resolves to through the same block list, refusing the connection if any resolved address is blocked. It runs for the initial request and for every redirect hop, because each hop connects afresh;
- a redirect policy that re-runs the parse-time guard on each hop, so a hop to a blocked literal or a downgrade to plain `http` is refused before a socket is opened, and that caps the number of hops.

A refusal surfaces to the caller as a typed `GuardedConnectError` naming the host and the refused address, and logs `Refused outbound connection to blocked address` with the host and address as structured fields.

### 1.3 Forward proxies

The guarded client honours `HTTP(S)_PROXY`, `ALL_PROXY` and `NO_PROXY`, and an explicitly configured proxy. Through a proxy, the client dials only the proxy, whose host is exempt from the resolver check, and the proxy resolves the destination hostname. **Behind a forward proxy, destination filtering for hostnames is the proxy's job.** The client still refuses, before anything is sent and on every redirect hop:

- a disallowed scheme;
- a literal loopback, private, link-local, carrier-grade NAT or reserved address in any encoding (decimal, hex, octal, IPv4-mapped, 6to4, Teredo, NAT64);
- `localhost` and `*.localhost` names on surfaces that deny loopback.

The resolved-address check applies to connections the client dials itself: no proxy configured, or a destination matching `NO_PROXY`. A URL that names the proxy host itself is exempt from the resolver check like the proxy connection.

## 2. Exemptions

- **Trusted hosts** — `SYSTEMPROMPT_TRUSTED_HTTP_HOSTS`, a comma-separated list of hostnames. A host named there may use plain `http` and may resolve into a blocked range. This is the operator's escape hatch for an internal inference server or tool server on a sealed network. Matching is exact and case-insensitive on the hostname; it is not a suffix or CIDR match.
- **Loopback** — `localhost` and literal loopback addresses are permitted by default for local development. Surfaces whose URL is chosen by the caller of an inference request, rather than by the operator, disable this exemption. One predicate decides what loopback is, in `crates/shared/models/src/net/loopback.rs`: an IP literal in `127.0.0.0/8` or `::1`, or the name `localhost` (any case, with at most one trailing dot). Names under `.localhost`, `0.0.0.0`, `::` and IPv4-mapped IPv6 forms are not loopback. The canonical form, used where a loopback address proves authorship, accepts only `localhost`, `127.0.0.1` and `::1`.

## 3. Which surface uses which layer

| Surface | Who chooses the URL | Guard |
|---|---|---|
| Gateway image fetch (Gemini URL images) | the inference caller | connect-time, loopback denied |
| Slack reply to `response_url` | Slack payload | connect-time |
| Teams reply to `serviceUrl` | Teams payload | connect-time |
| External MCP servers and their OAuth metadata | agent configuration and the remote server | connect-time |
| Governance webhooks | operator or dashboard | connect-time, plus parse-time per send |
| Authz hook, JWKS, client-metadata fetch | profile and OAuth discovery | connect-time |
| Teams token and OpenID endpoints | profile | parse-time; operator-configured constants |
| Provider base URLs, bundle sources, Vault | profile | parse-time; operator-configured |
| Document store: previews, Office codecs, PDF export | nobody | none needed: no outbound request is made |

The rule: any URL a request caller can influence goes through the connect-time guard. Operator-configured URLs may use the parse-time guard alone, because the operator is already trusted to point the platform at their own infrastructure.

The document store makes no outbound request at all. Office codecs parse package XML in-process and never follow an external part; the HTML preview is sanitised and served under a `default-src 'none'` sandbox so the viewer's browser loads nothing remote; PDF export (`documents_export {format: pdf}`, `GET /api/v1/documents/{id}/content?format=pdf`) renders from the codec projection with `pdf-writer` and the standard fonts, omits images rather than fetching them, and starts no subprocess. The only document-store traffic that leaves the binary is the event fan-out to connected clients and bridges, and the bridge's own calls to the gateway.

## 4. What the deployment still owns

The guard prevents the platform from being used as a proxy into its own network. It does not replace network egress policy:

- **Egress allow-lists** — a firewall or service mesh that restricts which destinations the binary may reach is the primary control. The guard is defence in depth against a mis-scoped allow-list.
- **Cloud metadata services** — on platforms with an instance metadata service, block it at the network layer as well. On Fly.io there is no IMDS on `169.254.169.254`; the platform's internal services live in `fdaa::/16`, which is inside the `fc00::/7` range the guard refuses.
- **Forward-proxy policy** — where outbound traffic leaves through a forward proxy, configure that proxy to refuse internal and metadata destinations; the binary cannot see what it resolves a hostname to.
- **Trusted-host hygiene** — every entry in `SYSTEMPROMPT_TRUSTED_HTTP_HOSTS` is a hole in the block list. Keep it to the hosts you operate.

## 5. Verification

`crates/tests/unit/shared/models/src/net.rs` and `net_policy.rs` cover the block list and proxy-environment parsing; `crates/tests/unit/shared/client/src/guarded.rs` and `guarded_policy.rs` cover a hostname resolving into a blocked range, redirect chains ending in a blocked range, an `https` to `http` downgrade hop, and the hop cap. `crates/tests/unit/app/gateway/src/image_fetch.rs` and `crates/tests/unit/domain/mcp/src/services/client/http_context.rs` drive the gateway and MCP surfaces end to end against a mock redirector and assert the blocked target receives no request. `guarded_policy.rs` also drives a capturing proxy: a hostname reaches the proxy without local DNS, and a blocked literal or a proxied redirect to loopback is refused before it is sent. `just test-ssrf-live` runs the real-DNS cases against `169.254.169.254.nip.io` and `metadata.google.internal`.
