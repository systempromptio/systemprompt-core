//! # systemprompt-ai
//!
//! Provider-agnostic LLM integration for systemprompt.io.
//!
//! `systemprompt-ai` is a [`domain`] layer crate that unifies Anthropic,
//! `OpenAI`, Gemini, and image-generation providers behind a single governed
//! pipeline with cost tracking, audit-trail persistence, and structured-output
//! validation.
//!
//! It exposes:
//!
//! - [`AiService`] — top-level orchestration of generation, tool execution,
//!   structured output, planning, Google-Search-grounded responses and text
//!   embeddings ([`AiService::embed`]).
//! - [`ImageService`] — image generation and persistence.
//! - [`ImageStorage`] / [`StorageConfig`] — local file-system blob storage for
//!   generated images.
//! - The [`AiExtension`] entrypoint that wires the crate into the
//!   [`systemprompt-extension`](systemprompt_extension) framework.
//! - Repository types ([`AiRequestRepository`], [`AiQuotaBucketRepository`], …)
//!   for persisting request audit rows, quota buckets, gateway policies, and
//!   safety findings.
//!
//! ## Error model
//!
//! All public service signatures return [`error::Result<T>`] (an alias for
//! `Result<T, AiError>`). [`AiError`](error::AiError) composes:
//!
//! - [`AiInferenceError`](systemprompt_models::errors::AiInferenceError) for
//!   the provider-trait seam
//! - the canonical [`RepositoryError`](systemprompt_traits::RepositoryError)
//!   for persistence
//! - common transport errors ([`reqwest::Error`], [`serde_json::Error`],
//!   [`std::io::Error`], [`regex::Error`]) and typed storage / stream causes
//! - structured variants for conditions the crate itself detects (an
//!   unconfigured or disabled provider, an unsupported capability, a rejected
//!   AI policy), each carrying the values that caused it
//!
//! The cross-domain [`AiProvider`](systemprompt_models::ai::AiProvider) seam
//! returns [`AiInferenceResult`](systemprompt_models::errors::AiInferenceResult)
//! from [`services::core::ai_service`].
//!
//! ## Feature flags
//!
//! This crate has no Cargo features — all functionality is always compiled.
//! `[package.metadata.docs.rs]` sets `all-features = true` for parity with
//! sibling crates that do.
//!
//! [`domain`]: https://github.com/systempromptio/systemprompt-core/blob/main/instructions/information/architecture.md
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod error;
pub(crate) mod extension;
pub mod jobs;
pub mod models;
mod provides;
pub mod repository;
pub(crate) mod schemas;
pub mod services;

pub use extension::AiExtension;

pub use services::core::{
    AiService, AiServiceProviders, Embedded, ImageService, ImageServiceParts, ProviderClients,
    WithheldEndpoint,
};

pub use services::storage::{ImageStorage, StorageConfig, StorageConfigError};
pub use services::tools::NoopToolProvider;
pub use systemprompt_models::ai::{GenerateResponseParams, GoogleSearchParams};

pub use systemprompt_models::ai::{
    AiMessage, AiRequest, AiRequestBuilder, AiResponse, EmbeddingRequest, EmbeddingResponse,
    EmbeddingUsage, MessageRole, ModelConfig, ModelHint, ModelPreferences, ProviderConfig,
    ResponseFormat, SamplingParams, SearchGroundedResponse, StructuredOutputOptions,
};

pub use systemprompt_models::ai::tools::{CallToolResult, McpTool, ToolCall};

pub use systemprompt_manifest::services::AiConfig;

pub use models::BillingSource;
pub use models::image_generation::{
    AspectRatio, GeneratedImageRecord, ImageGenerationRequest, ImageGenerationResponse,
    ImageResolution, ReferenceImage,
};

pub use services::providers::{GeminiImageProvider, ImageProvider, ImageProviderCapabilities};

pub use repository::{
    AiGatewayPolicyRepository, AiQuotaBucketRepository, AiRequestPayloadRepository,
    AiRequestRepository, AiSafetyFindingRepository, AiUsageReportRepository, GatewayPolicyRow,
    IncrementParams, InsertSafetyFinding, QuotaBucketDelta, QuotaBucketState, UpsertPayloadParams,
};

pub use services::personal_credentials::{PersonalKeyEntry, PersonalProviderCredentials};
pub use services::personal_keys::{
    PersonalKeyError, PersonalKeyRequest, credential_endpoints, credential_label,
    personal_credential, personal_credentials, store_personal_key, verify_personal_key,
};
pub use services::profile_usage::ProfileUsageService;
pub use services::upstream::{
    EndpointBinding, PresentedCredential, UpstreamCall, UpstreamDialect, UpstreamTarget,
    UpstreamTargetError,
};
