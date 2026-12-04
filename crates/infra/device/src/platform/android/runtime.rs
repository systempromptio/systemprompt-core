//! The Android runtime this crate reaches the Keystore through, captured once
//! at start-up, and the start-up work that needs the JVM.
//!
//! The binding library's JNI entry point calls [`initialise`] from the
//! application class before anything else. It installs the cryptography
//! provider the HTTP client needs, hands the application context to the
//! system certificate verifier, reads the container's directories and keeps
//! the virtual machine for the Keystore calls that follow. Nothing secret
//! crosses: the app passes its `Context` in and gets no value back.
//!
//! The context is the application `Context`, not an `Activity`, which would
//! be kept alive. A second call with the same context does nothing more.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::OnceLock;

use jni::objects::{JObject, JString};
use jni::strings::JNIStr;
use jni::{Env, JavaVM, jni_sig, jni_str};

use super::app_dirs::AppDirs;
use crate::platform::dirs::DirsError;

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

#[derive(Debug)]
pub(super) struct Runtime {
    vm: JavaVM,
    dirs: AppDirs,
}

impl Runtime {
    pub(super) const fn vm(&self) -> &JavaVM {
        &self.vm
    }

    pub(super) const fn dirs(&self) -> &AppDirs {
        &self.dirs
    }
}

pub(super) fn runtime() -> Option<&'static Runtime> {
    RUNTIME.get()
}

/// Why [`initialise`] failed. The app shows a fatal error: nothing in the
/// core works without it.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum InitialiseError {
    #[error("a start-up call into the JVM failed: {0}")]
    Jvm(#[from] jni::errors::Error),
    #[error("the app container is unusable: {0}")]
    Dirs(#[from] DirsError),
    #[error("the platform was initialised before with other directories")]
    Reinitialised,
}

pub fn initialise<'local>(
    env: &mut Env<'local>,
    context: JObject<'local>,
) -> Result<(), InitialiseError> {
    install_crypto_provider();
    let dirs = AppDirs::new(
        directory(env, &context, jni_str!("getFilesDir"))?,
        directory(env, &context, jni_str!("getCacheDir"))?,
        directory(env, &context, jni_str!("getNoBackupFilesDir"))?,
    )?;
    rustls_platform_verifier::android::init_with_env(env, context)?;
    let vm = env.get_java_vm()?;
    let runtime = RUNTIME.get_or_init(|| Runtime {
        vm,
        dirs: dirs.clone(),
    });
    if runtime.dirs != dirs {
        return Err(InitialiseError::Reinitialised);
    }
    Ok(())
}

// Why: the HTTP client is built without a cryptography provider, so one must
// be installed before the first client is built or the build panics. aws-lc-rs
// is the provider that offers the hybrid post-quantum group X25519MLKEM768.
fn install_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        tracing::debug!("the cryptography provider was installed concurrently");
    }
}

fn directory(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    getter: &'static JNIStr,
) -> Result<PathBuf, jni::errors::Error> {
    let file = env
        .call_method(context, getter, jni_sig!("()Ljava/io/File;"), &[])?
        .l()?;
    let path = env
        .call_method(
            &file,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}
