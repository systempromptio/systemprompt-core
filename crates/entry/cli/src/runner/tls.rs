//! The process-wide rustls crypto provider, installed before any TLS client
//! is built.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// Why: reqwest 0.13 is built with `rustls-no-provider` so the tree carries
// aws-lc-rs only (sqlx uses it too); rustls then needs a process-wide provider
// before the first client is built, or reqwest panics. aws-lc-rs is the
// provider that offers the hybrid post-quantum group X25519MLKEM768.
pub(super) fn install_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        tracing::debug!("rustls crypto provider was installed concurrently");
    }
}
