//! Path constants and service-category classification shared across API/CLI
//! surfaces.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod api_paths;
mod api_paths_device;
mod api_paths_documents;
mod api_paths_relative;
mod api_paths_sessions;
mod cli_paths;
mod service_category;

pub use api_paths::ApiPaths;
pub use cli_paths::CliPaths;
pub use service_category::ServiceCategory;
