# Changelog

## [0.91.0] - 2026-12-25

### Changed

- The crate carries `#![forbid(unsafe_code)]`.

## [0.89.0] - 2026-12-16

### Breaking

- **Breaking:** `ContextId::derived_from_client_session` takes the owning `UserId` and derives through the new `ContextId::derived_from_owned_session(user_id, session)`. A client chooses its session id, so two users naming the same one derived the same context, and the second user's gateway requests failed with 503 "conversation binding unavailable". Migrate a hook pipeline that joined gateway contexts through `derived_from_session` over the bare session uuid to `derived_from_owned_session(user_id, uuid)`. Contexts already derived are not re-keyed.

## [0.88.0] - 2026-11-30

### Added

- `McpEventId` and `McpEventKey`, and `headers::MCP_NAME`.

## [0.86.0] - 2026-11-23

### Added

- `PublicLinkId` and `DocumentInviteId`.

## [0.81.0] - 2026-11-12

### Breaking

- `SessionId`, `ClientId`, `ChallengeId`, `RefreshTokenFamilyId`, `PolicyId` and `QuotaSubjectId` are validated through `try_new` and `Deserialize`, and their `From<String>`/`From<&str>` impls are removed. Migrate by constructing external values with `try_new`.

### Added

- `headers` gains `ALL`, `PREFIXES`, `CLIENT_TO_VENDOR`, `PLATFORM_PREFIX`, `UPLOAD_TOKEN`, `BRIDGE_MANIFEST_SCHEMA`, `MCP_SESSION_ID`, `MCP_PROTOCOL_VERSION`, `MCP_METHOD`, `A2A_VERSION` and `INGESTION_EVENT_ID`.

## [0.77.0] - 2026-11-01

### Breaking

- **Breaking:** `AgentName::try_new` and its `Deserialize` refuse names over 64 bytes or outside ASCII letters, digits and `-_.:/`, so a stored name outside that set no longer parses; `AgentName::new` stays unchecked.

### Added

- `EditorId`, the client-chosen key of an editor holding a document lock.
- The brain identifiers: `BrainFactId` (`m_<uuid>`), the declared keys `FactKindId`, `TopicId`, `InterestId` and `WorkflowId`, the UUID-backed extraction, proposal, recall, dispute and revision ids, and `PipelineVersion`.
- The `MEMORY` (`x-systemprompt-memory`) and `MEMORY_IDS` (`x-systemprompt-memory-ids`) header constants.

## [0.76.0] - 2026-10-29

### Added

- `IssueReportId`, `NotificationId`, `NotificationSubscriptionId`, `NotificationRuleId` and `NotificationStreamId` (1-64 characters of lowercase ASCII letters, digits, `_` and `-`).

## [0.75.0] - 2026-10-28

### Added

- `DocumentUploadId` and `DocumentAccessRequestId`.

## [0.74.0] - 2026-10-27

### Added

- `DocumentId`, `DocumentFolderId`, `DocumentRevisionId`, `DocumentEditSessionId`, `ContentHash`, `DocumentNodeId`, `DocumentTemplateId`, `DriveDeviceId`, `DocumentOpId` and `DocumentCommentId`.

## [0.73.0] - 2026-10-25

### Breaking

- `ClientSessionId` accepts any 1–128 character printable ASCII token with no whitespace; it no longer requires a lowercase hyphenated UUID. `from_metadata_user_id` still normalises the UUID it parses.

### Added

- `CredentialId` and `EndpointId`, the keys of `services/ai/credentials.yaml` and of a provider's `endpoints:`.
- `TenantId::organization_uuid` is the one derivation of the organisation UUID hosts are configured with (it replaces `systemprompt_api::routes::gateway::bridge::canonicalize_org_uuid`).

## [0.71.0] - 2026-10-21

### Added

- `LeaseKey` and `AdvisoryLockKey`.

## [0.70.0] - 2026-10-18

### Added

- W3C `traceparent` parsing and formatting.

## [0.66.0] - 2026-10-13

### Added

- `AgentRunId` (`uuid` arm, the `agent_runs.id`) and `HostSessionId` (`non_empty`, the session id a coding-agent host reports for its own conversation).

## [0.63.0] - 2026-10-07

### Breaking

- `define_id!` gains a `checked` arm (trusted `new` plus validating `try_new`, no `From<String>`, validating `Deserialize`/`FromStr`) and a `uuid` arm (`generate`, `from_uuid`, `to_uuid`); unvalidated arms gain a non-empty `try_new` for edge input. Ids moved to `checked` no longer implement `From<String>` and reject empty input on deserialise: `UserId`, `AgentName`, `McpServerId`, `McpToolName`, `PluginId`, `SkillId`, `JobName`, `InstanceId`, `TenantId`, `PriceId`, `HookId`, the Slack and Teams ids, and the OAuth jti/refresh/auth-code ids. Migrate `.into()`/`::from()` call sites to `Id::new(..)` for trusted values or `Id::try_new(..)?` for external input.
- `UserId` is a checked opaque id: `try_new`/`Deserialize`/`FromStr` reject empty values, whitespace, control characters and the retired `"unset"` sentinel; `generate()` mints a UUIDv4 string.
- Moved to the `uuid` arm: `ScheduledJobId`, `LogId`, `FileId`, `ExecutionStepId`, `WebhookEndpointId`, `ConfigId`, `AiSafetyFindingId`, `AiQuotaBucketId` and `AiGatewayPolicyId`. Mint them with `generate()`.
- Sentinel constructors are removed: `AgentName::unset` is gone and `ContextId::legacy` is renamed `legacy_context_row`. "Absent" is `Option<Id>`.
- `IdValidationError` gains `Uuid { id_type, source }` and `Json { id_type, source }`, keeping the parse cause; it is no longer derived `PartialEq` (equality compares kind, id type and message). Migrate exhaustive matches.
- The bridge-local id duplicates move here: `MarketplaceRuleId`, `RuleName`, `SkillName`, `LibraryArtifactId`, `McpSessionId`, `HookSessionId`, `CommsMessageId` and `DeploymentOrganizationUuid` join the crate; `PluginId` and `SkillId` are the single definitions.

### Added

- `ExtensionId`, `TeamsAppId` and `CloudAppId` (checked, non-empty) and `ElevatedJobId` (UUID) type the extension metadata id, the Teams Bot Framework app id, the cloud tenant's hosting app and the bridge's elevated helper job.
- `ServiceName` (checked) and `CloudUserId` type service names and the cloud login user.
- `ScopeDimension`, `validate_scope_dimension` and `headers::SCOPE_PREFIX` (`x-systemprompt-scope-`) for gateway scope attribution.
- `gateway_hash` (moved from `systemprompt_models::gateway_hash`): the deterministic prefix hash that mints a `GatewayConversationId` identically on both sides of the bridge boundary.

### Changed

- The JSON `metadata.user_id` of a client session is decoded through a typed struct.

## [0.60.0] - 2026-09-23

### Breaking

- **Breaking:** `AnalyticsChangeId`, `AnalyticsFactId`, `AnalyticsSnapshotJobId`, `AnalyticsWorkerId`, `FunnelId` and `FunnelProgressId` are removed with the feedback engine and funnels; `EngagementEventId` moves to the `engagement` module (the public path is unchanged).
- **Breaking:** `InvocationAttributionId` and `DependencyVerificationId` are removed with the consumer invocation attribution and Git dependency verification they identified.

## [0.54.0] - 2026-09-16

### Removed

- **Breaking:** every `Eval*Id` (`EvalCaseId`, `EvalCampaignId`, `EvalExperimentId`, `EvalExecutionId`, `EvalRevisionId`, `EvalBudgetId`, `EvalReservationId`, `EvalSuggestionId`, `EvalApprovalId`, `EvalHoldoutProposalId`, `EvalWorkerId`) is removed.

### Added

- `headers::CLIENT_KIND` (`x-systemprompt-client`) and `headers::CLIENT_ATTESTATION` (`x-systemprompt-client-attestation`).

## [0.53.0] - 2026-09-15

### Breaking

- **Breaking:** `ActorKind::Agent { agent_id }` is an `AgentId`; `Actor::agent` takes an `AgentId` and `Actor::from_tool_name` takes `Option<&AgentId>`. Migrate by constructing the id with `AgentId::new`.
- **Breaking:** validated identifiers (`ContextId`, `AgentName`, `Email`, `ProfileName`, `ValidatedFilePath`, `ValidatedUrl`, `LocaleCode`, `McpServerId`, every `define_id!(…, non_empty | validated)` type) no longer expose `new` or `new_unchecked`; both could panic on runtime input. Migrate by calling `try_new(...)?` (or `?`-propagating `IdValidationError`), and use the dedicated constructors for platform-minted values: `ContextId::generate` / `ContextId::from_uuid`, `AgentName::{system, bridge, unset}`, `Email::local_admin`, `LocaleCode::english`, `SecretPatternId::high_entropy`.
- **Breaking:** `EntityRef::from_kind_and_id` returns `Result<EntityRef, IdValidationError>`; an empty id is refused instead of producing an unusable reference.

### Added

- `AiToolCallId::generate()`.
- `EvalCampaignId`, `ResourceInvocationId`, `ConsumerInstallationId`, `InstallationSessionBindingId`, `NativeSessionId`, `InventoryEntryId`, `AnalyticsChangeId`, `AnalyticsFactId` and `DependencyVerificationId`.
- `headers::USER_ROLES`, `AnalyticsSnapshotJobId`, `AnalyticsWorkerId` and `EvalHoldoutProposalId`.

### Fixed

- `define_token!` types (`JwtToken`, `ApiKeySecret`, `CloudAuthToken`, `SessionToken`, …) redact their `Debug` output the same way as `Display`; a `{:?}` of a struct holding a credential no longer prints it. `redacted()` slices on character boundaries, so a multibyte token cannot panic.

## [0.52.0] - 2026-09-14

### Breaking

- `ClientSessionId::from_metadata_user_id` returns `Result<Option<Self>, IdValidationError>` and also accepts a JSON object carrying `session_id`; a `_session_` suffix that is not a UUID is an error rather than `None`.
- `ContextId::derived_from_gateway_conversation(user_id, conversation)` takes the owner, so derived context ids are namespaced per user.

### Added

- Managed-resource identifiers: `ManagedSourceId`, `SourceSnapshotId`, `ManagedResourceId`, `ResourceRevisionId`, `PublicationReviewId`, `PublicationId`, `ManagedReconciliationId`, `WithdrawalProposalId`, `DistributionId`, `InstallationReceiptId`, `InvocationAttributionId`; evaluation identifiers `EvalSuggestionId` and `EvalApprovalId`.

### Removed

- `EvalRunId`, `EvalResultId`, `EvalPairId`, `EvalJudgeCallId`, `EvalRubricId` and `ContextId::derived_from_evaluation_run` with the judge-run surface.

## [0.50.0] - 2026-09-10

### Changed

- Module docs for the marketplace and plugin identifiers now describe the full identifier families they export.

## [0.49.0] - 2026-09-09

### Added

- `EvalWorkerId` identifies evaluator processes independently of their owning users.

- Typed identifiers for evaluation experiments, executions, resource revisions, budget accounts and reservations.

## [0.48.0] - 2026-09-08

### Added

- `ClientSessionId`, the caller's own session id carried inside `metadata.user_id`. Claude Code stamps every `/v1/messages` call with `user_<sha256>_account_<uuid>_session_<uuid>`, and the trailing UUID is the session id its hook events report. It is distinct from `SessionId`, which is the gateway's own attested `sess_` session shared by every run one credential drives.
- `ContextId::derived_from_client_session` derives a context from a `ClientSessionId` using the same namespace and bytes as `derived_from_session`, so a gateway request and the hook events of one Claude Code run land on the same context row.

## [0.44.0] - 2026-09-02

### Added

- `InstanceId`, the typed identifier for a replica. It keys the service registry, the event outbox origin, node-scoped scheduler runs, and the instance stamped on log, `logs` and `ai_requests` rows.

## [0.38.0] - 2026-08-25

### Added

- `DeviceId` identifies an enrolled device.

### Changed

- **Breaking:** `Id::new` is `Id::new_unchecked` on identifiers declared with the `validated` arm — it panics when the value fails its format rule, which the old name hid. Parse untrusted input with `try_new`. Identifiers declared `non_empty` keep `new`.

## [0.32.0] - 2026-08-18

### Breaking

- **Breaking:** `CheckoutSessionId` and `TransactionId` are removed with the cloud signup path; `PriceId` remains.

## [0.29.0] - 2026-08-05

### Added

- Evaluation identifiers: `EvalRunId`, `EvalCaseId`, `EvalResultId`, `EvalPairId`, `EvalJudgeCallId`, `EvalRubricId`.

## [0.26.0] - 2026-07-28

### Added

- `CallId` identifies one governed call, stable across every evaluation of it, so a policy that accumulates state can tell a re-evaluation from a new call.

## [0.23.0] - 2026-07-24

### Breaking

- **Breaking:** `ClientId::sync()` and the `sys_sync` client identifier are removed along with the cloud-sync feature that was their only consumer. Migrate by dropping references; there is no replacement.

## [0.21.1] - 2026-07-17

### Changed
- Source files now carry a Business Source License 1.1 header referencing <https://systemprompt.io>.

## [0.19.0] - 2026-07-02

### Breaking

- The minimum supported Rust version is 1.94.

### Changed

- Workspace version bump; no API changes in this crate.

## [0.17.0] - 2026-06-24

### Added

- Typed Slack (`SlackChannelId`, `SlackUserId`, `SlackWorkspaceId`) and Teams identifiers.

## [0.16.0] - 2026-06-22

### Breaking

- The minimum supported Rust version is 1.88.

## [0.14.0] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.1] - 2026-06-01

### Changed

- Workspace version bump; no API changes in this crate.

## [0.13.0] - 2026-05-28

### Removed

- `systemprompt_identifiers::bootstrap::{anonymous, bot, unknown, default, empty_sentinel}` are deleted, along with `UserId::{anonymous, system, bootstrap, is_anonymous, is_system}`. `UserId` values must originate from a row in the `users` table; the middleware persists one before constructing a request context.

## [0.12.0] - 2026-05-27

### Changed

- Workspace version bump; no API changes in this crate.

## [0.11.0] - 2026-05-20

### Added
- `ClientId::sync()` and `ClientId::bridge()` constructors for the well-known OAuth client identifiers used by the Service-JWT sync handshake and the bridge session flow.
- Typed header newtypes used by the sync client (`Authorization`, request identifiers) so call sites no longer pass borrowed `&str`.

## [0.10.0] - 2026-05-14

### Changed
- Version bump for the 0.10.0 workspace release. No changes to the public API.

## [0.9.2] - 2026-05-14

### Breaking
- **Breaking:** `SessionSource::Cowork` renamed to `SessionSource::Bridge`; `as_str` now returns `"bridge"` and `SessionSource::from_client_id("sp_bridge")` resolves to `SessionSource::Bridge`. Migrate by replacing `SessionSource::Cowork` with `SessionSource::Bridge` at call sites.
- **Breaking:** `ClientId::cowork()` renamed to `ClientId::bridge()` and returns `"sp_bridge"`. Migrate by replacing `ClientId::cowork()` with `ClientId::bridge()`.

## [0.1.18] - 2026-03-27

### Added
- `PROXY_VERIFIED` and `USER_PERMISSIONS` header constants for the proxy-verified identity flow.

### Changed
- Upgraded to the Rust 2024 edition.

### Removed
- Removed unused session ID helper methods.

## [0.1.3] - 2026-02-19

### Added
- `HookId` typed identifier with `generate()` support for hook catalogue entries.

## [0.1.2] - 2026-02-03

### Added
- `SessionSource::Mcp` variant for identifying MCP protocol sessions.

## [0.1.0] - 2026-02-02

### Changed
- First stable release; all workspace crates aligned at 0.1.0.

## [0.0.13] - 2026-01-26

### Added
- `PlaybookId` typed identifier for the playbook domain.

## [0.0.3] - 2026-01-22

### Fixed
- Schema validation now handles VIEW-based schemas.

### Added
- Migration system infrastructure.

## [0.0.2] - 2026-01-22

### Changed
- Each domain crate now owns its SQL schemas via the `Extension` trait, replacing the centralised module loaders in `systemprompt-loader`.

### Fixed
- `include_str!` paths no longer point outside the crate directory, allowing the crate to compile standalone when downloaded from crates.io.

## [0.0.1] - 2026-01-21

### Added
- Initial release.
