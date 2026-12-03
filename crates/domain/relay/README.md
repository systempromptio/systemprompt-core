# systemprompt-relay

The remote-control relay's domain: the devices of a person that may hold a
relay socket, the one-time pairing tokens a desktop shows and a phone claims,
the hub that forwards opaque end-to-end-encrypted envelopes between a person's
desktops and phones, presence, the typed rate, size and ring limits, the
sweeper, the audit events, the desktop change hint and the storage of the
mobile sign-in grants.

The relay never sees plaintext: it reads an envelope's version and recipient,
stamps the authenticated sender, and forwards or briefly holds the rest.

The HTTP routes, the WebSocket endpoint and the mobile sign-in routes live in
`systemprompt-relay-entry`.
