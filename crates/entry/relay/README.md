# systemprompt-relay-entry

The relay's entry surface over `systemprompt-relay`:

- `GET {RELAY_BASE}/desktop` and `GET {RELAY_BASE}/device`: the WebSockets a
  desktop (its own person token) and a phone (its device credential) hold.
- `POST /pairings` (desktop), `POST /pairings/claim` (phone),
  `GET /devices` and `DELETE /devices/{id}` (desktop).
- The phone's sign-in under `/mobile`: discovery, the consent page, the
  decision, the code exchange with PKCE S256, refresh, session and sign-out.

Every route authenticates in its handler and denies by default. The phone's
token is issued by the deployment's token authority, bound to its device row,
and refused once that device is revoked.
