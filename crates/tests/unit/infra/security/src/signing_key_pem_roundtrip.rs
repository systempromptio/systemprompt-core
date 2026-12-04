//! The cloud path syncs the signing key as a base64 PEM secret and the
//! bootstrap materializes it back into the authority.
//!
//! This verifies that transform is lossless: the reloaded key keeps the same
//! `kid`, so the JWKS a restarted/secret-sourced machine publishes matches the
//! tokens it mints. Both key types round-trip, and a PKCS#8 key of any other
//! type is refused by its algorithm identifier rather than misread.

use std::path::PathBuf;

use base64::Engine;
use systemprompt_security::keys::{KeyError, SigningAlgorithm, TokenPublicKey, TokenSigningKey};
use uuid::Uuid;

const EC_P256_PKCS8_PEM: &str = "-----BEGIN PRIVATE KEY-----
MEECAQAwEwYHKoZIzj0CAQYIKoZIzj0DAQcEJzAlAgEBBCABAgMEBQYHCAkKCwwN
Dg8QERITFBUWFxgZGhscHR4fIA==
-----END PRIVATE KEY-----
";

const EC_P256_SPKI_PEM: &str = "-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEAwoRGB8mLTQ7QklQV15lbHN6gYiP
lp2kq7K5wMfO1dzj6vH4/wYNFBsiKTA3PkVMU1phaG92fYSLkpmgp661vA==
-----END PUBLIC KEY-----
";

const EC_PUBLIC_KEY_OID: &str = "1.2.840.10045.2.1";

fn both_key_types() -> [TokenSigningKey; 2] {
    [
        systemprompt_test_fixtures::test_key(systemprompt_test_fixtures::AUTHORITY_KEY_INDEX),
        TokenSigningKey::generate_ed25519().expect("generate ed25519 key"),
    ]
}

// Why: the tests below all assert that one key survives a round trip, which
// says nothing about whether generation produces a new key each time. If it
// did not, every deployment would sign with the same key and every `kid` would
// collide in the JWKS.
#[test]
fn generating_twice_yields_two_distinct_keys() {
    let first = TokenSigningKey::generate_ed25519().expect("generate first key");
    let second = TokenSigningKey::generate_ed25519().expect("generate second key");

    assert_ne!(
        first.kid(),
        second.kid(),
        "two keys sharing a kid collide in the JWKS"
    );
    assert_ne!(
        first.to_pkcs8_pem().expect("first pem"),
        second.to_pkcs8_pem().expect("second pem"),
        "a generator that repeats itself gives every deployment one signing key"
    );
}

#[test]
fn pem_base64_roundtrip_preserves_kid_and_algorithm_for_both_key_types() {
    for key in both_key_types() {
        let pem = key.to_pkcs8_pem().expect("encode pem");

        let encoded = base64::engine::general_purpose::STANDARD.encode(pem.as_bytes());
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&encoded)
            .expect("decode base64");
        let pem_back = String::from_utf8(decoded).expect("utf8 pem");

        let reloaded = TokenSigningKey::from_pkcs8_pem(&pem_back).expect("reload from pem");

        assert_eq!(key.kid(), reloaded.kid());
        assert_eq!(key.algorithm(), reloaded.algorithm());
    }
}

#[test]
fn each_key_type_signs_with_its_own_algorithm() {
    let [rsa, ed25519] = both_key_types();
    assert_eq!(rsa.algorithm(), SigningAlgorithm::Rs256);
    assert_eq!(ed25519.algorithm(), SigningAlgorithm::EdDsa);
}

#[test]
fn public_key_pem_roundtrip_preserves_kid_for_both_key_types() {
    for key in both_key_types() {
        let public = TokenPublicKey::from_spki_pem(&key.public_key_pem().expect("spki pem"))
            .expect("reload spki");
        assert_eq!(public.kid().expect("kid"), key.kid());
        assert_eq!(public.algorithm(), key.algorithm());
        assert_eq!(public.jwk().expect("jwk"), key.jwk());
    }
}

#[test]
fn an_ec_p256_private_key_is_refused_by_its_algorithm_identifier() {
    let err = TokenSigningKey::from_pkcs8_pem(EC_P256_PKCS8_PEM)
        .expect_err("an EC key must not load as a token key");
    assert!(
        matches!(err, KeyError::UnsupportedKeyAlgorithm { ref oid } if oid.to_string() == EC_PUBLIC_KEY_OID),
        "expected UnsupportedKeyAlgorithm({EC_PUBLIC_KEY_OID}), got {err:?}"
    );
}

#[test]
fn an_ec_p256_public_key_is_refused_by_its_algorithm_identifier() {
    let err = TokenPublicKey::from_spki_pem(EC_P256_SPKI_PEM)
        .expect_err("an EC public key must not load as a token key");
    assert!(
        matches!(err, KeyError::UnsupportedKeyAlgorithm { ref oid } if oid.to_string() == EC_PUBLIC_KEY_OID),
        "expected UnsupportedKeyAlgorithm({EC_PUBLIC_KEY_OID}), got {err:?}"
    );
}

fn temp_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("sp-signkey-{tag}-{}.pem", Uuid::new_v4().simple()))
}

#[test]
fn debug_shows_kid_but_not_private_material() {
    let key = TokenSigningKey::generate_ed25519().expect("generate key");
    let rendered = format!("{key:?}");
    assert!(rendered.contains("TokenSigningKey"));
    assert!(
        rendered.contains(key.kid()),
        "debug output surfaces the kid"
    );
    assert!(
        !rendered.contains("PRIVATE KEY"),
        "debug output must not leak PEM private key material"
    );
}

#[test]
fn write_pem_file_then_load_roundtrips_via_disk() {
    for key in both_key_types() {
        let path = temp_path("roundtrip");
        key.write_pem_file(&path).expect("write pem to disk");

        let reloaded = TokenSigningKey::load_from_pem_file(&path).expect("load pem from disk");
        std::fs::remove_file(&path).ok();
        assert_eq!(key.kid(), reloaded.kid());
    }
}

#[cfg(unix)]
#[test]
fn write_pem_file_creates_the_private_key_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let key = systemprompt_test_fixtures::test_key(systemprompt_test_fixtures::AUTHORITY_KEY_INDEX);
    let path = temp_path("mode");
    key.write_pem_file(&path).expect("write pem to disk");

    let mode = std::fs::metadata(&path)
        .expect("stat pem")
        .permissions()
        .mode()
        & 0o777;
    std::fs::remove_file(&path).ok();
    assert_eq!(
        mode, 0o600,
        "the private key must never be readable by others"
    );
}

#[test]
fn load_from_missing_file_is_an_io_error() {
    let path = temp_path("missing");
    let err = TokenSigningKey::load_from_pem_file(&path).expect_err("missing file must fail");
    assert!(
        matches!(err, KeyError::Io { .. }),
        "a missing PEM file must surface as an Io error, got {err:?}"
    );
}

#[test]
fn write_to_a_nonexistent_directory_is_an_io_error() {
    let key = TokenSigningKey::generate_ed25519().expect("generate key");
    let path = PathBuf::from("/nonexistent-sp-dir-xyz").join("key.pem");
    let err = key
        .write_pem_file(&path)
        .expect_err("write into a missing dir must fail");
    assert!(
        matches!(err, KeyError::Io { .. }),
        "writing under a missing directory must surface as an Io error, got {err:?}"
    );
}
