//! The generator's jobs: the content prerender, page prerender and
//! copy-extension-assets jobs the generator member contributes, and the
//! copy-extension-assets step a publish pipeline calls directly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod content_prerender;
mod copy_assets;
mod copy_assets_job;
mod page_prerender;

pub use content_prerender::ContentPrerenderJob;
pub use copy_assets::{
    copy_admitted_assets, copy_asset, declared_assets, execute_copy_extension_assets,
};
pub use copy_assets_job::{COPY_EXTENSION_ASSETS_JOB, CopyExtensionAssetsJob};
pub use page_prerender::PagePrerenderJob;
