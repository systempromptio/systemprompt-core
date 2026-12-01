# systemprompt-update

[![Crates.io](https://img.shields.io/crates/v/systemprompt-update.svg?style=flat-square)](https://crates.io/crates/systemprompt-update)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-update?style=flat-square)](https://docs.rs/systemprompt-update)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Self-update for the systemprompt.io desktop products: the release feed, a verified streaming download, the install strategies and relaunch.

An `UpdateTarget` names the product (the bridge or the harness), its running version and platform, the feed it asks and the directory downloads are staged in. The caller supplies the HTTP client and how each request is authenticated. A download is refused unless its size and SHA-256 match the manifest, and can be cancelled between chunks. The install strategy is the target's: replace the binary in place, replace the macOS app bundle, unpack a Linux tarball, or run the product's own installer and quit.

**Layer**: Infra. Device infrastructure linked by the bridge and the desktop harness; it depends on no server crate above the shared layer. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.
