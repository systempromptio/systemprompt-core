//! The file tools: `knowledge_asset_upload`, `knowledge_asset_link` and
//! `knowledge_request_upload`.
//!
//! An upload in the call carries its bytes in base64 and is held to the same
//! limit as the upload route. A link is signed ([`super::links`]) only after
//! the caller's access was checked: a download link for a file of a document
//! they may read, an upload link for a document they may write. A server with
//! no link key answers both link tools with a refusal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::ErrorData as McpError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_extension::mcp::{McpOutputSchema, McpToolHandler};
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId, McpExecutionId};
use systemprompt_models::execution::context::RequestContext;
use systemprompt_models::knowledge::KnowledgeLevel;
use systemprompt_models::knowledge::exchange::{KnowledgeAssetUploaded, KnowledgeAssetView};

use super::KnowledgeMcpTools;
use super::links::{KnowledgeLinks, KnowledgeSignedLink};
use super::support::{caller, tool_error};
use crate::backend::{KnowledgeFailure, KnowledgeRequestCaller, KnowledgeUpload};
use crate::paths::MAX_ASSET_BYTES;

/// A file to attach, its bytes in base64.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct AssetUploadInput {
    pub document_id: KnowledgeDocumentId,
    pub name: String,
    pub content_base64: String,
}

/// The attached file, and whether it was already there.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct AssetUploadOutput(pub KnowledgeAssetUploaded);

/// One file of a document to link.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct AssetLinkInput {
    pub document_id: KnowledgeDocumentId,
    pub asset_id: KnowledgeAssetId,
}

/// A file and a signed link that downloads it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct AssetLinkOutput {
    pub asset: KnowledgeAssetView,
    pub link: KnowledgeSignedLink,
}

/// A document to upload a large file into.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct RequestUploadInput {
    pub document_id: KnowledgeDocumentId,
}

/// A signed link a file can be posted to, and the largest file it takes.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RequestUploadOutput {
    pub link: KnowledgeSignedLink,
    pub max_bytes: usize,
}

macro_rules! files_tool {
    ($handler:ident, $name:literal, $about:literal, $read_only:literal, $input:ty, $output:ty, $run:path) => {
        #[doc = concat!("The `", $name, "` tool.")]
        #[derive(Debug, Clone, Copy)]
        pub struct $handler<'a> {
            pub tools: &'a KnowledgeMcpTools,
        }

        impl McpToolHandler for $handler<'_> {
            type Input = $input;
            type Output = $output;

            fn tool_name(&self) -> &'static str {
                $name
            }

            fn description(&self) -> &'static str {
                $about
            }

            fn read_only(&self) -> bool {
                $read_only
            }

            async fn handle(
                &self,
                input: $input,
                ctx: &RequestContext,
                _exec_id: &McpExecutionId,
            ) -> Result<($output, String), McpError> {
                let who = caller(ctx)?;
                let reply = $run(self.tools, &who, input).await?;
                Ok((reply, $name.to_owned()))
            }
        }
    };
}

macro_rules! files_output {
    ($name:ident, $artifact:literal) => {
        impl McpOutputSchema for $name {
            fn artifact_type() -> &'static str {
                $artifact
            }

            fn terse_wire(&self) -> bool {
                true
            }
        }
    };
}

files_output!(AssetUploadOutput, "knowledge_asset_upload");
files_output!(AssetLinkOutput, "knowledge_asset_link");
files_output!(RequestUploadOutput, "knowledge_request_upload");

files_tool!(
    AssetUploadHandler,
    "knowledge_asset_upload",
    "Attach a file to a knowledge document; its content is given in base64.",
    false,
    AssetUploadInput,
    AssetUploadOutput,
    asset_upload
);

files_tool!(
    AssetLinkHandler,
    "knowledge_asset_link",
    "Get a signed link, valid for 15 minutes, that downloads a file of a knowledge document.",
    true,
    AssetLinkInput,
    AssetLinkOutput,
    asset_link
);

files_tool!(
    RequestUploadHandler,
    "knowledge_request_upload",
    "Get a signed link, valid for 15 minutes, to post a large file into a knowledge document.",
    true,
    RequestUploadInput,
    RequestUploadOutput,
    request_upload
);

async fn asset_upload(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: AssetUploadInput,
) -> Result<AssetUploadOutput, McpError> {
    let bytes = STANDARD
        .decode(input.content_base64.as_bytes())
        .map_err(|error| tool_error(KnowledgeFailure::AssetRefused(Box::new(error))))?;
    if bytes.len() > MAX_ASSET_BYTES {
        return Err(tool_error(KnowledgeFailure::TooLarge {
            limit: MAX_ASSET_BYTES as u64,
        }));
    }
    let upload = KnowledgeUpload {
        name: input.name,
        bytes,
    };
    let uploaded = tools
        .backend()
        .upload_asset(who, &input.document_id, upload)
        .await
        .map_err(tool_error)?;
    Ok(AssetUploadOutput(uploaded))
}

async fn asset_link(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: AssetLinkInput,
) -> Result<AssetLinkOutput, McpError> {
    let links = signer(tools)?;
    let asset = tools
        .backend()
        .list_assets(who, &input.document_id)
        .await
        .map_err(tool_error)?
        .assets
        .into_iter()
        .find(|asset| asset.id == input.asset_id)
        .ok_or_else(|| tool_error(KnowledgeFailure::NotFound))?;
    let link = links.download(&asset.id, chrono::Utc::now());
    Ok(AssetLinkOutput { asset, link })
}

async fn request_upload(
    tools: &KnowledgeMcpTools,
    who: &KnowledgeRequestCaller,
    input: RequestUploadInput,
) -> Result<RequestUploadOutput, McpError> {
    let links = signer(tools)?;
    let read = tools
        .backend()
        .read_document(who, &input.document_id, None)
        .await
        .map_err(tool_error)?;
    if read.level < KnowledgeLevel::Write {
        return Err(tool_error(KnowledgeFailure::Forbidden));
    }
    Ok(RequestUploadOutput {
        link: links.upload(&input.document_id, &who.user_id, chrono::Utc::now()),
        max_bytes: MAX_ASSET_BYTES,
    })
}

fn signer(tools: &KnowledgeMcpTools) -> Result<&KnowledgeLinks, McpError> {
    tools.links().ok_or_else(|| {
        McpError::invalid_params(
            "signed knowledge links are not configured on this server",
            None,
        )
    })
}
