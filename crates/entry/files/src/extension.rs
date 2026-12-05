//! [`FilesHttpExtension`] (`files-http`): the document store's HTTP surface
//! and the files commands.
//!
//! With `http` it contributes the document route set at `/api/v1/documents`,
//! the upload set at `/api/v1/uploads`, the issue set at `/api/v1/issues`
//! (the user gate, a user request context, the `issues` rate scope, the
//! content-and-misc role group), the public-link set at `/s` and the folder
//! set at `/api/v1/document-folders`, the open
//! [`DynFilesSurface`](systemprompt_extension::router::DynFilesSurface)
//! the API mount builds the live-page broker from (see [`crate::http`]), the
//! open
//! [`DynDriveSurface`](systemprompt_extension::router::DynDriveSurface)
//! the bridge Drive feed is built from, and the open
//! [`FilesHttpSettings`](crate::http::FilesHttpSettings) it copies out of the
//! application configuration, and provides sealed the
//! [`FilesHttpRepositories`](crate::http::FilesHttpRepositories) those routes
//! read and, after governance, the
//! [`FilesHttpHost`](crate::http::host::FilesHttpHost): the user provider and
//! the client-address resolver, withheld when no user provider is provided. The
//! API keeps the live-page broker's layering: the two-stage token and user
//! gates, the policies and the shared documents rate scope.
//!
//! With `cli` it contributes the `core files` group under the kernel's
//! `core` group, and the operator's `admin documents` group under the
//! kernel's `admin` group, which reads the `DocumentsHandlesSlot` the
//! `documents` member provides and is granted the caller's CLI session. The
//! `core files` commands resolve the `Arc<FileRepository>` the `files`
//! member provides, which this member `requires`, and the kernel's open
//! `Arc<FilesConfig>` and `Arc<dyn FileStorage>` seeds. `/api/v1/files`
//! stays reserved to the kernel and the `/files/*` static fallback is
//! kernel-served.
//!
//! | profile disables | document, upload, public-link, issue and bridge Drive routes | CLI |
//! |---|---|---|
//! | `files-http` | 404 | `core files` and `admin documents` refused at dispatch |
//! | `files` | boot refused (`files` is a required member) | |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

pub const FILES_HTTP_EXTENSION: &str = "files-http";

/// The member that contributes the files commands.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilesHttpExtension;

impl Extension for FilesHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: FILES_HTTP_EXTENSION,
            name: "Files HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    #[cfg_attr(
        not(any(feature = "http", feature = "cli")),
        expect(
            unused_variables,
            reason = "the member contributes its surface only with the http feature and its commands only with the cli feature"
        )
    )]
    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        #[cfg(feature = "http")]
        surface::contribute(c);
        #[cfg(feature = "cli")]
        commands::contribute(c);
        Ok(())
    }
}

#[cfg(feature = "http")]
mod surface {
    use std::sync::Arc;

    use systemprompt_database::DbPool;
    use systemprompt_documents::live_pages::LivePageRepository;
    use systemprompt_extension::prelude::*;
    use systemprompt_extension::router::{DynDriveSurface, DynFilesSurface};
    use systemprompt_users::UserRepository;

    use systemprompt_manifest::Config;

    use crate::http::documents::public_link::public_link_routes;
    use crate::http::documents::{documents_routes, folders_routes};
    use crate::http::drive::FilesDriveSurface;
    use crate::http::host::files_http_host;
    use crate::http::issues::issues_routes;
    use crate::http::uploads::uploads_routes;
    use crate::http::{FilesHttpRepositories, FilesHttpSettings, FilesHttpSurface};

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.provide(
            |_r: &Resolved<'_>| -> Result<DynFilesSurface, ProvideError> {
                Ok(Arc::new(FilesHttpSurface))
            },
        )
        .provide(
            |_r: &Resolved<'_>| -> Result<DynDriveSurface, ProvideError> {
                Ok(Arc::new(FilesDriveSurface))
            },
        )
        .provide(
            |r: &Resolved<'_>| -> Result<FilesHttpSettings, ProvideError> {
                let config = r.get::<Arc<Config>>()?;
                Ok(FilesHttpSettings::of(&config))
            },
        )
        .provide_sealed(repositories)
        .provide_sealed_after_governance(files_http_host)
        .routes(issues_routes())
        .routes(public_link_routes())
        .routes(folders_routes())
        .routes(documents_routes())
        .routes(uploads_routes());
    }

    fn repositories(r: &Resolved<'_>) -> Result<Arc<FilesHttpRepositories>, ProvideError> {
        let db = r.get::<DbPool>()?;
        Ok(Arc::new(FilesHttpRepositories {
            users: Arc::new(UserRepository::new(&db)),
            live_pages: Arc::new(LivePageRepository::new(&db)),
        }))
    }
}

#[cfg(feature = "cli")]
mod commands {
    use std::sync::Arc;

    use systemprompt_extension::cli::{CommandClaim, CommandDecl, KernelGrant, parents};
    use systemprompt_extension::prelude::*;
    use systemprompt_files::FileRepository;
    use systemprompt_files::documents::DocumentsHandlesSlot;

    use crate::cli::FilesCommands;
    use crate::cli::documents::DocumentsCommands;

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.requires::<Arc<FileRepository>>().command(
            CommandDecl::group_under::<parents::Core, FilesCommands>()
                .claiming(&[CommandClaim::PreservesData, CommandClaim::DirectDatabase]),
        );
        c.requires::<DocumentsHandlesSlot>().command(
            CommandDecl::group_under::<parents::Admin, DocumentsCommands>()
                .requesting(&[KernelGrant::CallerSession]),
        );
    }
}
