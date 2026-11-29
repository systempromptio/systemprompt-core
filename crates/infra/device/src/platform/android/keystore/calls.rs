//! The Java calls behind each Keystore operation: creating a key (with the
//! user-presence requirement where it is asked for), opening a cipher,
//! adding the authenticated data, finishing a cipher and wiping the arrays
//! that held plaintext.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use jni::objects::{JByteArray, JObject};
use jni::{Env, JValue, jni_sig, jni_str};
use zeroize::Zeroizing;

use super::super::cipher::{KeyProtection, KeySpec};
use super::{
    ANDROID_11, AUTH_BIOMETRIC_STRONG_OR_DEVICE_CREDENTIAL, Failure, KEY_BITS, PROVIDER,
    PURPOSE_ENCRYPT_DECRYPT, TRANSFORMATION, builder_call, sdk_level, string_array,
};

pub(super) fn create_key<'local>(
    env: &mut Env<'local>,
    key: &KeySpec,
) -> Result<JObject<'local>, Failure> {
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
pub(super) fn require_user_presence<'local>(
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

pub(super) fn cipher<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Failure> {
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

pub(super) fn update_aad(
    env: &mut Env<'_>,
    cipher: &JObject<'_>,
    aad: &[u8],
) -> Result<(), Failure> {
    let aad = env.byte_array_from_slice(aad)?;
    env.call_method(
        cipher,
        jni_str!("updateAAD"),
        jni_sig!("([B)V"),
        &[JValue::Object(&aad)],
    )?;
    Ok(())
}

pub(super) fn byte_array<'local>(
    env: &Env<'local>,
    value: JObject<'local>,
) -> Result<Vec<u8>, Failure> {
    let array = env.cast_local::<JByteArray>(value)?;
    Ok(env.convert_byte_array(&array)?)
}

pub(super) fn wipe(env: &Env<'_>, array: &JByteArray<'_>, len: usize) -> Result<(), Failure> {
    array.set_region(env, 0, &vec![0i8; len])?;
    Ok(())
}

pub(super) fn do_final(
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
