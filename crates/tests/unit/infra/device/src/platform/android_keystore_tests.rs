//! The Android sealer's envelope, nonce handling and error mapping, driven on
//! the host through a fake Keystore behind the same cipher trait.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_device::platform::android::{
    CipherError, Encrypted, IV_LEN, KeyProtection, KeySpec, KeystoreCipher, KeystoreSealer, TAG_LEN,
};
use systemprompt_device::secure::{Sealer, SecureError, Zeroizing};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const DEVICE_MAGIC: &[u8] = b"spak1\0";
const PRESENCE_MAGIC: &[u8] = b"spau1\0";

/// A record's place: the key alias and the nonce it was sealed under.
type RecordKey = (String, Vec<u8>);

/// What one encryption sealed: its authenticated data, the ciphertext it
/// returned and the plaintext it opens to.
#[derive(Debug)]
struct Record {
    aad: Vec<u8>,
    ciphertext: Vec<u8>,
    plaintext: Vec<u8>,
}

#[derive(Debug, Default)]
struct State {
    records: HashMap<RecordKey, Record>,
    counter: u64,
    deleted: Vec<String>,
    fail_encrypt: Vec<CipherError>,
    fail_decrypt: Vec<CipherError>,
    short_iv: bool,
}

/// Keeps every encryption as a record keyed by alias and nonce; a ciphertext
/// opens only under the alias, nonce and authenticated data it was made with.
#[derive(Debug, Clone, Default)]
struct FakeKeystore(Arc<Mutex<State>>);

impl FakeKeystore {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl KeystoreCipher for FakeKeystore {
    fn encrypt(
        &self,
        key: &KeySpec,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<Encrypted, CipherError> {
        self.with(|state| {
            if !state.fail_encrypt.is_empty() {
                return Err(state.fail_encrypt.remove(0));
            }
            state.counter += 1;
            let mut iv = vec![0u8; IV_LEN];
            iv[..8].copy_from_slice(&state.counter.to_be_bytes());
            if state.short_iv {
                iv.truncate(8);
            }
            let mut ciphertext: Vec<u8> = plaintext.iter().map(|byte| byte ^ 0x5a).collect();
            ciphertext.extend_from_slice(&[0xa5; TAG_LEN]);
            state.records.insert(
                (key.alias().to_owned(), iv.clone()),
                Record {
                    aad: aad.to_vec(),
                    ciphertext: ciphertext.clone(),
                    plaintext: plaintext.to_vec(),
                },
            );
            Ok(Encrypted { iv, ciphertext })
        })
    }

    fn decrypt(
        &self,
        key: &KeySpec,
        iv: &[u8; IV_LEN],
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CipherError> {
        self.with(|state| {
            if !state.fail_decrypt.is_empty() {
                return Err(state.fail_decrypt.remove(0));
            }
            match state.records.get(&(key.alias().to_owned(), iv.to_vec())) {
                Some(record) if record.aad == aad && record.ciphertext == ciphertext => {
                    Ok(Zeroizing::new(record.plaintext.clone()))
                },
                _ => Err(CipherError::Tampered),
            }
        })
    }

    fn delete_key(&self, key: &KeySpec) -> Result<(), CipherError> {
        self.with(|state| {
            state.records.retain(|(alias, _), _| alias != key.alias());
            state.deleted.push(key.alias().to_owned());
        });
        Ok(())
    }
}

fn device_sealer(app_id: &str, keystore: &FakeKeystore) -> KeystoreSealer<FakeKeystore> {
    KeystoreSealer::new(
        KeySpec::new(app_id, KeyProtection::Device),
        keystore.clone(),
    )
}

fn presence() -> Result<KeyProtection, Box<dyn std::error::Error>> {
    Ok(KeyProtection::UserPresence {
        validity: NonZeroU32::new(30).ok_or("zero validity")?,
    })
}

#[test]
fn a_sealed_value_opens_and_its_envelope_is_magic_nonce_then_ciphertext() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    let sealed = sealer.seal(b"sp_pat_secret")?;
    assert!(sealed.starts_with(DEVICE_MAGIC));
    assert_eq!(
        sealed.len(),
        DEVICE_MAGIC.len() + IV_LEN + b"sp_pat_secret".len() + TAG_LEN
    );
    assert!(!sealed.windows(13).any(|w| w == b"sp_pat_secret"));
    assert_eq!(sealer.open(&sealed)?.as_slice(), b"sp_pat_secret");
    assert!(sealer.available());
    Ok(())
}

#[test]
fn each_seal_carries_the_nonce_the_keystore_chose() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    let first = sealer.seal(b"same")?;
    let second = sealer.seal(b"same")?;
    let nonce = |sealed: &[u8]| sealed[DEVICE_MAGIC.len()..DEVICE_MAGIC.len() + IV_LEN].to_vec();
    assert_ne!(nonce(&first), nonce(&second));
    assert_eq!(sealer.open(&first)?.as_slice(), b"same");
    assert_eq!(sealer.open(&second)?.as_slice(), b"same");
    Ok(())
}

#[test]
fn a_nonce_that_is_not_96_bits_fails_the_seal_without_rejecting_anything() {
    let keystore = FakeKeystore::default();
    keystore.with(|state| state.short_iv = true);
    let sealed = device_sealer("io.example.app", &keystore).seal(b"secret");
    assert!(matches!(sealed, Err(SecureError::Unavailable { .. })));
}

#[test]
fn empty_foreign_and_truncated_ciphertexts_are_refused() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    assert!(matches!(sealer.open(b""), Err(SecureError::Empty)));
    assert!(matches!(
        sealer.open(b"garbage-and-more"),
        Err(SecureError::Rejected { .. })
    ));
    let sealed = sealer.seal(b"secret")?;
    let header = DEVICE_MAGIC.len() + IV_LEN;
    for cut in [DEVICE_MAGIC.len() + 4, header, header + TAG_LEN - 1] {
        assert!(matches!(
            sealer.open(&sealed[..cut]),
            Err(SecureError::Rejected { .. })
        ));
    }
    Ok(())
}

#[test]
fn a_tampered_ciphertext_is_rejected() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    let mut sealed = sealer.seal(b"secret")?;
    let last = sealed.len() - 1;
    sealed[last] ^= 1;
    assert!(matches!(
        sealer.open(&sealed),
        Err(SecureError::Rejected { .. })
    ));
    Ok(())
}

#[test]
fn another_apps_key_rejects_the_ciphertext() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealed = device_sealer("io.example.app", &keystore).seal(b"secret")?;
    let other = device_sealer("io.example.other", &keystore);
    assert!(matches!(
        other.open(&sealed),
        Err(SecureError::Rejected { .. })
    ));
    Ok(())
}

#[test]
fn a_device_sealer_does_not_open_what_the_user_presence_key_sealed() -> TestResult {
    let keystore = FakeKeystore::default();
    let gated = KeystoreSealer::new(
        KeySpec::new("io.example.app", presence()?),
        keystore.clone(),
    );
    let sealed = gated.seal(b"secret")?;
    assert!(sealed.starts_with(PRESENCE_MAGIC));
    let device = device_sealer("io.example.app", &keystore);
    assert!(matches!(
        device.open(&sealed),
        Err(SecureError::Rejected { .. })
    ));
    assert_eq!(gated.open(&sealed)?.as_slice(), b"secret");
    Ok(())
}

#[test]
fn a_key_that_needs_the_user_asks_for_presence_and_keeps_the_ciphertext() -> TestResult {
    let keystore = FakeKeystore::default();
    let gated = KeystoreSealer::new(
        KeySpec::new("io.example.app", presence()?),
        keystore.clone(),
    );
    let sealed = gated.seal(b"secret")?;
    keystore.with(|state| state.fail_decrypt.push(CipherError::UserPresenceRequired));
    let refused = gated.open(&sealed);
    assert!(matches!(&refused, Err(SecureError::UserPresenceRequired)));
    assert!(refused.is_err_and(|error| error.keeps_ciphertext()));
    assert_eq!(gated.open(&sealed)?.as_slice(), b"secret");
    keystore.with(|state| state.fail_encrypt.push(CipherError::UserPresenceRequired));
    assert!(matches!(
        gated.seal(b"next"),
        Err(SecureError::UserPresenceRequired)
    ));
    Ok(())
}

#[test]
fn an_invalidated_key_is_replaced_on_the_next_seal() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    let old = sealer.seal(b"old")?;
    keystore.with(|state| state.fail_encrypt.push(CipherError::KeyInvalidated));
    let fresh = sealer.seal(b"fresh")?;
    assert_eq!(
        keystore.with(|state| state.deleted.clone()),
        vec!["io.example.app sealing key".to_owned()]
    );
    assert_eq!(sealer.open(&fresh)?.as_slice(), b"fresh");
    assert!(matches!(
        sealer.open(&old),
        Err(SecureError::Rejected { .. })
    ));
    Ok(())
}

#[test]
fn a_missing_or_dead_key_rejects_and_an_unusable_keystore_keeps_the_ciphertext() -> TestResult {
    let keystore = FakeKeystore::default();
    let sealer = device_sealer("io.example.app", &keystore);
    let sealed = sealer.seal(b"secret")?;
    for (error, rejected) in [
        (CipherError::KeyAbsent, true),
        (CipherError::KeyInvalidated, true),
        (CipherError::Tampered, true),
        (
            CipherError::Unavailable {
                reason: "locked".to_owned(),
            },
            false,
        ),
    ] {
        keystore.with(|state| state.fail_decrypt.push(error));
        let opened = sealer.open(&sealed);
        assert_eq!(
            matches!(opened, Err(SecureError::Rejected { .. })),
            rejected
        );
        assert_eq!(
            opened.is_err_and(|error| error.keeps_ciphertext()),
            !rejected
        );
    }
    Ok(())
}

#[test]
fn java_exceptions_map_by_class_name_dotted_or_slashed() {
    assert_eq!(
        CipherError::from_exception_class(
            "android.security.keystore.UserNotAuthenticatedException"
        ),
        CipherError::UserPresenceRequired
    );
    assert_eq!(
        CipherError::from_exception_class(
            "android/security/keystore/KeyPermanentlyInvalidatedException"
        ),
        CipherError::KeyInvalidated
    );
    assert_eq!(
        CipherError::from_exception_class("javax.crypto.AEADBadTagException"),
        CipherError::Tampered
    );
    assert!(matches!(
        CipherError::from_exception_class("java.security.ProviderException"),
        CipherError::Unavailable { reason } if reason.contains("java.security.ProviderException")
    ));
}

#[test]
fn each_app_and_protection_has_its_own_alias() -> TestResult {
    let device = KeySpec::new("io.example.app", KeyProtection::Device);
    let gated = KeySpec::new("io.example.app", presence()?);
    let other = KeySpec::new("io.example.other", KeyProtection::Device);
    assert_eq!(device.alias(), "io.example.app sealing key");
    assert_ne!(device.alias(), gated.alias());
    assert_ne!(device.alias(), other.alias());
    assert_eq!(gated.protection(), presence()?);
    Ok(())
}
