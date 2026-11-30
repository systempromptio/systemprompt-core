# systemprompt-scripted-instance

A scripted stand-in for a systemprompt instance and the model behind it, as a
library and a binary. Tests start it in-process through
`ScriptedInstance::builder()`; a product outside the Rust test process starts
the binary and reads the one JSON line it prints:

```text
{"base_url":"http://10.0.2.2:8080","local_url":"http://0.0.0.0:8080","pat":"..."}
```

`base_url` is the origin the instance names itself by in every URL it hands
out; `local_url` is the address it listens on.

## Options for a phone

| Option | Meaning |
|---|---|
| `--bind <ADDR>` | The address to listen on, loopback by default. Use `0.0.0.0` for an emulator or a container. |
| `--port <PORT>` | The port, ephemeral by default. |
| `--public-origin <URL>` | The origin used for `base_url` and every URL the instance hands out (token issuer, hook token endpoint, inference gateway). An Android emulator reaches the host as `http://10.0.2.2:<port>`. |
| `--phone-script <FILE>` | Load every phone fixture from one JSON file, described below. |

A request that names a session, approval, document or schedule the script does
not hold answers 404 with `error_key` `unscripted`, and is flagged as
unscripted in the request log.

## The phone script file

The file is JSON and every section is optional. Each section holds the
contract types of `systemprompt_models`, exactly as the instance serves
them, so a value is written the way a client would read it.

| Section | Holds |
|---|---|
| `sessions` | Each a `summary` (`SessionSummary`), `events` (each an AG-UI event and its `turn`, numbered from 0 in order), `drop_after` (the first stream connection closes after that many events), `reconnect_delay_ms` (with `drop_after`, every later connection waits that long before it answers, so a client is seen reconnecting) and `hold_open` (a stream that has served the log stays open; otherwise a finished session's stream ends with the `end` frame a real instance sends, and a running one's just closes, which a client reads as a drop). Each event is served as a `session_event` frame. The stream and the session read serve the redacted client projection: every tool-call argument reads `[redacted]`. |
| `approvals` | Each `{"state": "pending", "view": ApprovalView}`, `{"state": "refused_by_policy", "view": ...}` (an allow is answered `403` `approval_policy_denied`, a deny is recorded), `{"state": "decision_drops", "view": ...}` (every decision's connection breaks mid-answer, a transport fault) or `{"state": "decided_elsewhere", "view": ..., "outcome": ..., "decided_by": ..., "decided_at": ...}`. |
| `schedules` | `ScheduleSummary` values. |
| `agents` | `AgentCard` values, served by the agents registry. |
| `notifications` | `Notification` values already in the feed. The feed is newest first and paged as core's is: `limit` (50 by default) and `since`, the `next_cursor` of the page before. |
| `refuse_mark_read` | When `true`, every mark read is answered `403` with `error_key` `mark_read_refused` and changes nothing. |
| `refuse_push_registration` | When `true`, every push-token registration is answered `503` with `error_key` `push_registration_failed` and registers nothing. |
| `documents` | Each a `detail` (`DriveDetail`), its `comments` (`DriveComment`) and an optional `outline` (`DriveOutline`, served by the body read `GET /api/v1/documents/{id}/read?view=outline`; a document without one is unscripted there). Each is listed by `GET /api/v1/documents` under the id its read answers, in the folder its detail names, beside the Drive sync store's documents at the top level. The listing takes `query`, `folder`, `limit` (50 by default) and `cursor` (the offset of the next page); folders come with the first page. |
| (`--document PATH=FILE`) | A document seeded into the Drive sync store by path is listed at the top level and read (`GET /api/v1/documents/{id}`) under the id its listing names, as the detail its entry and head revision make; its comments and body are not scripted. Comments of a phone-script document are resolved and reopened by `POST .../comments/{comment_id}/resolve` and `.../reopen`, which stamp or clear `resolved_at` and `resolved_by`. |
| `document_folders` | `DriveFolder` values, listed inside their `parent_id` (the top level when absent). |
| `people` | `DrivePerson` values the people lookup (`GET /api/v1/documents/people?ids=...`) names; an id it does not hold is left out. |
| `pairing_codes` | Codes the code exchange redeems once each. A code redeemed once answers `401` with `error_key` `exchange_code_expired` after that, and a code never issued answers `401` with `exchange_code_unknown`, as a real instance does. |
| `refused_pairing_codes` | Each `{"code": ..., "refusal": {"kind": "expired"}}` (answered `401`, `exchange_code_expired`) or `{"kind": "rate_limited", "retry_after_secs": 30}` (answered `429`, with `Retry-After` when given), on every attempt. |
| `refuse_credential_after_mints` | How many session mints from the personal access token the instance answers (a sign-in's own mint counts); every later one, as at a restore or a refresh, is `401`, and so is every request with a session token from then on, so the app shows the refused-credential sign-out. `1` lets a pairing sign-in through and refuses the next restore. |
| `appearance` | `branding` (`InstanceBranding`: `display_name`, `logo_url`, `theme_css_url`, `sign_in_hint`, `docs_url`, `contact_email`), `theme` and `theme_mode` (`system`, `light`, `dark`). Discovery serves the branding (its display name defaults to `Scripted Instance`); the manifest signs it in as `branding`, and the theme as the harness settings of one marketplace that carries no plugin. |
| `manifest_delay_ms` | Holds every manifest answer back by that many milliseconds, so a syncing state can be observed. |
| `clients` | The discovery document's `clients` section (`DiscoveryClients`), including `attachments` (`AttachmentLimits`). Without `attachments` the instance accepts no upload. |
| `member_policy` | The phone member policy (`PhoneMemberPolicy`). It is signed into the manifest as `members`. |
| `mode_policy` | The instance mode policy (`InstanceModePolicy`); every mode when absent. |
| `android_package` | `version` and `path` of the APK the download route serves, relative to the script's directory. The release feed names its SHA-256. |

Timestamps are RFC 3339 strings. A complete example:

```json
{
  "sessions": [
    {
      "summary": {
        "context_id": "7f1c2a4e-5b6d-4e8f-9a0b-1c2d3e4f5a6b",
        "title": "Tidy the docs",
        "agent": "scripted-agent",
        "mode": "remote",
        "provenance": { "kind": "instance" },
        "state": "running",
        "pending_approvals": 1,
        "created_at": "2026-11-28T10:00:00Z",
        "updated_at": "2026-11-28T10:05:00Z"
      },
      "events": [
        { "turn": 0, "event": { "type": "STEP_STARTED", "timestamp": "2026-11-28T10:00:01Z", "stepName": "plan" } },
        { "turn": 0, "event": { "type": "TOOL_CALL_ARGS", "timestamp": "2026-11-28T10:00:02Z", "toolCallId": "call-1", "delta": "{\"path\":\"README.md\"}" } },
        {
          "turn": 0,
          "event": {
            "type": "MESSAGES_SNAPSHOT",
            "timestamp": "2026-11-28T10:00:03Z",
            "messages": [
              { "id": "m1", "role": "user", "content": "Tidy the docs" },
              { "id": "m2", "role": "assistant", "toolCalls": [ { "id": "call-1", "type": "function", "function": { "name": "edit", "arguments": "{\"path\":\"README.md\"}" } } ] }
            ]
          }
        }
      ],
      "drop_after": 2,
      "hold_open": false
    }
  ],
  "approvals": [
    {
      "state": "pending",
      "view": {
        "call_id": "call-approve-1",
        "context_id": "7f1c2a4e-5b6d-4e8f-9a0b-1c2d3e4f5a6b",
        "agent": "scripted-agent",
        "mode": "remote",
        "provenance": { "kind": "instance" },
        "tool": "edit",
        "summary": "Edit README.md",
        "requested_at": "2026-11-28T10:00:02Z",
        "expires_at": "2099-01-01T00:00:00Z"
      }
    }
  ],
  "schedules": [
    {
      "id": "0b6c8a52-3f0e-4c1d-9e2a-7b5d4c3a2f10",
      "name": "Nightly triage",
      "agent": "scripted-agent",
      "workspace": { "kind": "none" },
      "cadence": { "cron": "0 2 * * *" },
      "state": { "state": "active" },
      "created_at": "2026-11-27T09:00:00Z"
    }
  ],
  "agents": [
    {
      "name": "scripted-agent",
      "description": "An agent",
      "supportedInterfaces": [ { "url": "http://127.0.0.1/agent", "protocolBinding": "JSONRPC", "protocolVersion": "1.0.0" } ],
      "version": "1.0.0",
      "capabilities": { "streaming": true },
      "defaultInputModes": [ "text/plain" ],
      "defaultOutputModes": [ "text/plain" ]
    }
  ],
  "notifications": [
    {
      "id": "5d7e9f10-2a3b-4c5d-8e6f-7a8b9c0d1e2f",
      "recipient": "scripted-user",
      "kind": "approval.requested",
      "stream": null,
      "actor": "scripted-user",
      "actor_is_agent": true,
      "via_agent": "scripted-agent",
      "subjects": [],
      "attention": "human",
      "attention_reason": "default",
      "action": {
        "prompt": "Review the call",
        "open_url": null,
        "document_id": null,
        "comment_id": null,
        "kind": "approval.requested",
        "actor": "scripted-user"
      },
      "title": "An approval is waiting",
      "body": "",
      "coalesce_count": 1,
      "first_event_at": "2026-11-28T10:00:02Z",
      "last_event_at": "2026-11-28T10:00:02Z",
      "created_at": "2026-11-28T10:00:02Z",
      "read_at": null,
      "escalated_from": null,
      "escalation_note": null,
      "held_until": null,
      "delivery_state": "delivered"
    }
  ],
  "documents": [
    {
      "detail": {
        "document": {
          "id": "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f",
          "name": "Plan",
          "format": "markdown",
          "mime_type": "text/markdown",
          "head_revision_id": "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d",
          "owner_user_id": "scripted-user",
          "created_at": "2026-11-28T09:00:00Z",
          "updated_at": "2026-11-28T09:30:00Z"
        },
        "head": {
          "id": "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d",
          "document_id": "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f",
          "content_sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
          "author_user_id": "scripted-user",
          "actor_kind": "user",
          "origin_kind": "edit",
          "created_at": "2026-11-28T09:30:00Z"
        },
        "my_access": "owner"
      },
      "comments": [
        {
          "id": "6e5d4c3b-2a19-4f8e-9d7c-6b5a4f3e2d1c",
          "anchor": { "node": "p1", "find": "first step" },
          "author_user_id": "scripted-user",
          "body": "Is this the first step?",
          "created_at": "2026-11-28T09:40:00Z"
        }
      ]
    }
  ],
  "pairing_codes": [ "PAIR-1234" ],
  "clients": {
    "android": {
      "app_id": "io.example.app",
      "min_version": "1.2.0",
      "download_path": "/v1/bridge/download/android"
    },
    "attachments": {
      "max_bytes": 10485760,
      "allowed_types": [ "image/*", "application/pdf" ]
    }
  },
  "member_policy": {
    "features": { "documents": "disabled", "approvals": "required" }
  },
  "mode_policy": { "allowed": [ "remote" ] },
  "android_package": { "version": "1.4.0", "path": "app.apk" }
}
```

Started as:

```text
systemprompt-scripted-instance --bind 0.0.0.0 --port 8080 \
  --public-origin http://10.0.2.2:8080 --phone-script phone.json
```
