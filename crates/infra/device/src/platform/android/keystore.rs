//! The Android Keystore over JNI: one non-exportable AES-256-GCM key per
//! alias, created inside the Keystore (in secure hardware where the device
//! has it) and used only through `javax.crypto.Cipher`.
//!
//! Every Java exception is caught on the thread that raised it and mapped by
//! its class through [`CipherError::from_exception_class`]. The Java arrays
//! that held plaintext are overwritten with zeros before they are released.
//! Key creation is serialised, so two seals racing on a first launch do not
//! each generate a key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use jni::errors::Error as JniError;
use jni::objects::{JByteArray, JObject};
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::{Env, JValue, jni_sig, jni_str};
use parking_lot::Mutex;
use zeroize::Zeroizing;

use super::cipher::{CipherError, Encrypted, IV_LEN, KeyProtection, KeySpec, KeystoreCipher};
use super::runtime::runtime;

const PROVIDER: &str = "AndroidKeyStore";
const TRANSFORMATION: &str = "AES/GCM/NoPadding";
const ENCRYPT_MODE: i32 = 1;
const DECRYPT_MODE: i32 = 2;
const PURPOSE_ENCRYPT_DECRYPT: i32 = 1 | 2;
const KEY_BITS: i32 = 256;
const TAG_BITS: i32 = 128;
const AUTH_BIOMETRIC_STRONG_OR_DEVICE_CREDENTIAL: i32 = 2 | 1;
const ANDROID_11: i32 = 30;

enum Failure {
    Jni(JniError),
    Cipher(CipherError),
}

impl From<JniError> for Failure {
    fn from(error: JniError) -> Self {
        Self::Jni(error)
    }
}

impl From<CipherError> for Failure {
    fn from(error: CipherError) -> Self {
        Self::Cipher(error)
    }
}

impl Failure {
    fn into_cipher(self) -> CipherError {
        match self {
            Self::Cipher(error) => error,
            Self::Jni(JniError::CaughtJavaException { name, .. }) => {
                CipherError::from_exception_class(&name)
            },
            Self::Jni(other) => CipherError::Unavailable {
                reason: other.to_string(),
            },
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct JniKeystore {
    creating: Mutex<()>,
}

fn with_env<T>(body: impl FnOnce(&mut Env<'_>) -> Result<T, Failure>) -> Result<T, CipherError> {
    let Some(runtime) = runtime() else {
        return Err(CipherError::Unavailable {
            reason: "the Android platform was not initialised".to_owned(),
        });
    };
    runtime
        .vm()
        .attach_current_thread(|env| -> Result<T, Failure> {
            body(env).map_err(|failure| match failure {
                Failure::Jni(JniError::JavaException) => match env.exception_catch() {
                    Err(caught) => Failure::Jni(caught),
                    Ok(()) => Failure::Jni(JniError::JavaException),
                },
                other => other,
            })
        })
        .map_err(Failure::into_cipher)
}

fn keystore<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Failure> {
    let provider = env.new_string(PROVIDER)?;
    let store = env
        .call_static_method(
            jni_str!("java/security/KeyStore"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
            &[JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &store,
        jni_str!("load"),
        jni_sig!("(Ljava/security/KeyStore$LoadStoreParameter;)V"),
        &[JValue::Object(&JObject::default())],
    )?;
    Ok(store)
}

fn existing_key<'local>(
    env: &mut Env<'local>,
    key: &KeySpec,
) -> Result<Option<JObject<'local>>, Failure> {
    let store = keystore(env)?;
    let alias = env.new_string(key.alias())?;
    let found = env
        .call_method(
            &store,
            jni_str!("getKey"),
            jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
            &[JValue::Object(&alias), JValue::Object(&JObject::default())],
        )?
        .l()?;
    Ok((!found.is_null()).then_some(found))
}

fn builder_call<'local, 'sig, 'sig_args>(
    env: &mut Env<'local>,
    builder: &JObject<'local>,
    name: &'static JNIStr,
    signature: impl AsRef<MethodSignature<'sig, 'sig_args>>,
    arguments: &[JValue<'_>],
) -> Result<(), Failure> {
    env.call_method(builder, name, signature, arguments)?;
    Ok(())
}

fn string_array<'local>(env: &mut Env<'local>, value: &str) -> Result<JObject<'local>, Failure> {
    let element = env.new_string(value)?;
    let array = env.new_object_array(1, jni_str!("java/lang/String"), &element)?;
    Ok(array.into())
}

fn sdk_level(env: &mut Env<'_>) -> Result<i32, Failure> {
    Ok(env
        .get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()?)
}

fn create_key<'local>(env: &mut Env<'local>, key: &KeySpec) -> Result<JObject<'local>, Failure> {
    let alias = env.new_string(key.alias())?;
    let builder = env.new_object(
        jni_str!("android/security/keystore/KeyGenParameterSpec$Builder"),
        jni_sig!("(Ljava/lang/String;I)V"),
        &[JValue::Object(&alias), JValue::Int(PURPOSE_ENCRYPT_DECRYPT)],
    )?;
    let modes = string_array(env, "GCM")?;
    builder_call(
        env,
        &builder,
        jni_str!("setBlockModes"),
        jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Object(&modes)],
    )?;
    let paddings = string_array(env, "NoPadding")?;
    builder_call(
        env,
        &builder,
        jni_str!("setEncryptionPaddings"),
        jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Object(&paddings)],
    )?;
    builder_call(
        env,
        &builder,
        jni_str!("setKeySize"),
        jni_sig!("(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Int(KEY_BITS)],
    )?;
    if let KeyProtection::UserPresence { validity } = key.protection() {
        require_user_presence(
            env,
            &builder,
            i32::try_from(validity.get()).unwrap_or(i32::MAX),
        )?;
    }
    let spec = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
            &[],
        )?
        .l()?;
    let algorithm = env.new_string("AES")?;
    let provider = env.new_string(PROVIDER)?;
    let generator = env
        .call_static_method(
            jni_str!("javax/crypto/KeyGenerator"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"),
            &[JValue::Object(&algorithm), JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &generator,
        jni_str!("init"),
        jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
        &[JValue::Object(&spec)],
    )?;
    Ok(env
        .call_method(
            &generator,
            jni_str!("generateKey"),
            jni_sig!("()Ljavax/crypto/SecretKey;"),
            &[],
        )?
        .l()?)
}

// Why: Android 11 replaced the validity-duration setter with one that also
// names the accepted authenticators; the app's minimum is Android 8.
fn require_user_presence<'local>(
    env: &mut Env<'local>,
    builder: &JObject<'local>,
    validity_seconds: i32,
) -> Result<(), Failure> {
    builder_call(
        env,
        builder,
        jni_str!("setUserAuthenticationRequired"),
        jni_sig!("(Z)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Bool(true)],
    )?;
    if sdk_level(env)? >= ANDROID_11 {
        builder_call(
            env,
            builder,
            jni_str!("setUserAuthenticationParameters"),
            jni_sig!("(II)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[
                JValue::Int(validity_seconds),
                JValue::Int(AUTH_BIOMETRIC_STRONG_OR_DEVICE_CREDENTIAL),
            ],
        )
    } else {
        builder_call(
            env,
            builder,
            jni_str!("setUserAuthenticationValidityDurationSeconds"),
            jni_sig!("(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
            &[JValue::Int(validity_seconds)],
        )
    }
}

fn cipher<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Failure> {
    let transformation = env.new_string(TRANSFORMATION)?;
    Ok(env
        .call_static_method(
            jni_str!("javax/crypto/Cipher"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
            &[JValue::Object(&transformation)],
        )?
        .l()?)
}

fn update_aad(env: &mut Env<'_>, cipher: &JObject<'_>, aad: &[u8]) -> Result<(), Failure> {
    let aad = env.byte_array_from_slice(aad)?;
    env.call_method(
        cipher,
        jni_str!("updateAAD"),
        jni_sig!("([B)V"),
        &[JValue::Object(&aad)],
    )?;
    Ok(())
}

fn byte_array<'local>(env: &mut Env<'local>, value: JObject<'local>) -> Result<Vec<u8>, Failure> {
    let array = env.cast_local::<JByteArray>(value)?;
    Ok(env.convert_byte_array(&array)?)
}

fn wipe(env: &Env<'_>, array: &JByteArray<'_>, len: usize) -> Result<(), Failure> {
    array.set_region(env, 0, &vec![0i8; len])?;
    Ok(())
}

fn do_final(
    env: &mut Env<'_>,
    cipher: &JObject<'_>,
    input: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let input_array = env.byte_array_from_slice(input)?;
    let output = env
        .call_method(
            cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&input_array)],
        )?
        .l()?;
    let output = env.cast_local::<JByteArray>(output)?;
    let opened = Zeroizing::new(env.convert_byte_array(&output)?);
    wipe(env, &output, opened.len())?;
    Ok(opened)
}

impl KeystoreCipher for JniKeystore {
    fn encrypt(
        &self,
        key: &KeySpec,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<Encrypted, CipherError> {
        with_env(|env| {
            let secret = match existing_key(env, key)? {
                Some(secret) => secret,
                None => {
                    let _creating = self.creating.lock();
                    match existing_key(env, key)? {
                        Some(secret) => secret,
                        None => create_key(env, key)?,
                    }
                },
            };
            let cipher = cipher(env)?;
            env.call_method(
                &cipher,
                jni_str!("init"),
                jni_sig!("(ILjava/security/Key;)V"),
                &[JValue::Int(ENCRYPT_MODE), JValue::Object(&secret)],
            )?;
            update_aad(env, &cipher, aad)?;
            let input = env.byte_array_from_slice(plaintext)?;
            let sealed = env
                .call_method(
                    &cipher,
                    jni_str!("doFinal"),
                    jni_sig!("([B)[B"),
                    &[JValue::Object(&input)],
                )
                .map_err(Failure::from);
            wipe(env, &input, plaintext.len())?;
            let ciphertext = byte_array(env, sealed?.l()?)?;
            let iv = env
                .call_method(&cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])?
                .l()?;
            Ok(Encrypted {
                iv: byte_array(env, iv)?,
                ciphertext,
            })
        })
    }

    fn decrypt(
        &self,
        key: &KeySpec,
        iv: &[u8; IV_LEN],
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CipherError> {
        with_env(|env| {
            let Some(secret) = existing_key(env, key)? else {
                return Err(CipherError::KeyAbsent.into());
            };
            let nonce = env.byte_array_from_slice(iv)?;
            let parameters = env.new_object(
                jni_str!("javax/crypto/spec/GCMParameterSpec"),
                jni_sig!("(I[B)V"),
                &[JValue::Int(TAG_BITS), JValue::Object(&nonce)],
            )?;
            let cipher = cipher(env)?;
            env.call_method(
                &cipher,
                jni_str!("init"),
                jni_sig!("(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"),
                &[
                    JValue::Int(DECRYPT_MODE),
                    JValue::Object(&secret),
                    JValue::Object(&parameters),
                ],
            )?;
            update_aad(env, &cipher, aad)?;
            do_final(env, &cipher, ciphertext)
        })
    }

    fn delete_key(&self, key: &KeySpec) -> Result<(), CipherError> {
        with_env(|env| {
            let store = keystore(env)?;
            let alias = env.new_string(key.alias())?;
            env.call_method(
                &store,
                jni_str!("deleteEntry"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&alias)],
            )?;
            Ok(())
        })
    }
}
