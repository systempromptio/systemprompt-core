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
//! # Logging
//!
//! The initialiser also routes the library's tracing to logcat under the tag
//! [`LOGCAT_TAG`]: info and above everywhere, and in a debug build the
//! session stream's trace lines too (each body end, server frame and
//! reconnect), read with `adb logcat -s systemprompt:V`.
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

pub const LOGCAT_TAG: &str = "systemprompt";

pub fn initialise_platform<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    install_logcat();
    env.with_env(|env| initialise(env, context))
        .resolve::<ThrowRuntimeExAndDefault>();
}

fn install_logcat() {
    use tracing_subscriber::filter::{LevelFilter, Targets};
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    let streams = if cfg!(debug_assertions) {
        LevelFilter::TRACE
    } else {
        LevelFilter::INFO
    };
    let filter = Targets::new()
        .with_default(LevelFilter::INFO)
        .with_target("systemprompt_client::streams", streams);
    let installed = tracing_subscriber::registry()
        .with(paranoid_android::layer(LOGCAT_TAG))
        .with(filter)
        .try_init();
    if let Err(error) = installed {
        tracing::debug!(%error, "a tracing subscriber was already installed");
    }
}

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
