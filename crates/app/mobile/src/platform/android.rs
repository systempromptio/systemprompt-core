//! Android: the JNI start-up entry and the device slice.
//!
//! # Binding the start-up entry
//!
//! The JVM finds a native method by a symbol that spells out the Java
//! package and class that declare it, so the symbol cannot live in core: a
//! fork with its own package name would never bind it. Core exports
//! [`initialise_platform`], which does the work, and the
//! [`android_initialiser!`](crate::android_initialiser) macro, which the
//! binding library invokes once with the symbol of its own `NativeLibrary`
//! class:
//!
//! ```ignore
//! systemprompt_mobile::android_initialiser!(
//!     Java_io_systemprompt_mobile_NativeLibrary_initialisePlatform
//! );
//! ```
//!
//! The Kotlin side declares `@JvmStatic external fun
//! initialisePlatform(context: Context)` on that class and calls it with the
//! application context first thing in `Application.onCreate`. A failure is
//! thrown to Kotlin as a `RuntimeException`; the app shows a fatal screen.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

pub use jni;
use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JObject};
use systemprompt_device::platform::android::{
    AppDirs, SealedFileStore, app_dirs, initialise, platform_install_id,
};
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_device::secure::{Sealer, platform_sealer};

use crate::error::MobileError;

/// The body of the JNI start-up entry: initialises the device platform with
/// the JVM and the application context, or throws.
pub fn initialise_platform<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    env.with_env(|env| initialise(env, context))
        .resolve::<ThrowRuntimeExAndDefault>();
}

/// Defines the JNI start-up entry under the symbol `$symbol`, which names
/// the binding library's own `NativeLibrary.initialisePlatform`.
#[macro_export]
macro_rules! android_initialiser {
    ($symbol:ident) => {
        #[expect(
            unsafe_code,
            reason = "the JVM binds a native method by its unmangled symbol name"
        )]
        #[unsafe(no_mangle)]
        pub extern "system" fn $symbol<'local>(
            env: $crate::platform::android::jni::EnvUnowned<'local>,
            class: $crate::platform::android::jni::objects::JClass<'local>,
            context: $crate::platform::android::jni::objects::JObject<'local>,
        ) {
            $crate::platform::android::initialise_platform(env, class, context);
        }
    };
}

/// Checks that the JNI initialiser has run, which installed the
/// cryptography provider and the certificate verifier.
pub fn prepare() -> Result<(), MobileError> {
    if app_dirs().is_none() || rustls::crypto::CryptoProvider::get_default().is_none() {
        return Err(MobileError::PlatformNotInitialised);
    }
    Ok(())
}

/// The device slice on Android: the Keystore sealer, the sealed-file
/// credential store, this install's id and the container's directories.
pub struct DeviceSlice {
    dirs: AppDirs,
    sealer: Arc<dyn Sealer>,
    store: SealedFileStore,
    install_id: InstallId,
}

impl fmt::Debug for DeviceSlice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceSlice")
            .field("dirs", &self.dirs)
            .finish_non_exhaustive()
    }
}

impl DeviceSlice {
    pub fn open(app_id: &str) -> Result<Self, MobileError> {
        let dirs = app_dirs()
            .ok_or(MobileError::PlatformNotInitialised)?
            .clone();
        let sealer = platform_sealer(app_id);
        let store = SealedFileStore::new(dirs.clone(), Arc::clone(&sealer));
        let install_id = platform_install_id()?;
        Ok(Self {
            dirs,
            sealer,
            store,
            install_id,
        })
    }

    #[must_use]
    pub const fn dirs(&self) -> &AppDirs {
        &self.dirs
    }

    #[must_use]
    pub fn sealer(&self) -> Arc<dyn Sealer> {
        Arc::clone(&self.sealer)
    }

    #[must_use]
    pub const fn credentials(&self) -> &SealedFileStore {
        &self.store
    }

    #[must_use]
    pub const fn install_id(&self) -> &InstallId {
        &self.install_id
    }
}

#[cfg(target_os = "android")]
impl From<systemprompt_device::platform::android::InitialiseError> for MobileError {
    fn from(error: systemprompt_device::platform::android::InitialiseError) -> Self {
        tracing::error!(%error, "the Android platform failed to initialise");
        Self::PlatformNotInitialised
    }
}
