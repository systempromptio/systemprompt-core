//! The public half of a token signing key, of either supported type.
//!
//! A key's type is read from the `AlgorithmIdentifier` OID of its encoding:
//! `rsaEncryption` is an RSA key that verifies RS256, `id-Ed25519` an Ed25519
//! key that verifies `EdDSA`. Any other OID is refused as
//! [`KeyError::UnsupportedKeyAlgorithm`]; the decoder never tries one parser
//! and falls back to another. A key's `kid` is the base64url (no padding)
//! SHA-256 of its DER-encoded `SubjectPublicKeyInfo`, the same rule for both
//! types.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{VerifyingKey, pkcs8 as ed_pkcs8};
use jsonwebtoken::DecodingKey;
use rsa::pkcs8::der::pem::PemLabel;
use rsa::pkcs8::{
    DecodePublicKey, Document, EncodePublicKey, LineEnding, ObjectIdentifier,
    SubjectPublicKeyInfoRef,
};
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, RsaPublicKey};
use sha2::{Digest, Sha256};

use crate::keys::token_key::SigningAlgorithm;
use crate::keys::{Jwk, KeyError};

const RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const ID_ED25519: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.112");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyType {
    Rsa,
    Ed25519,
}

pub(crate) fn key_type(oid: ObjectIdentifier) -> Result<KeyType, KeyError> {
    if oid == RSA_ENCRYPTION {
        Ok(KeyType::Rsa)
    } else if oid == ID_ED25519 {
        Ok(KeyType::Ed25519)
    } else {
        Err(KeyError::UnsupportedKeyAlgorithm { oid })
    }
}

/// The public half of a token key: RSA (RS256) or Ed25519 (`EdDSA`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenPublicKey {
    Rsa(RsaPublicKey),
    Ed25519(VerifyingKey),
}

impl TokenPublicKey {
    pub fn from_spki_pem(pem: &str) -> Result<Self, KeyError> {
        let (label, document) =
            Document::from_pem(pem).map_err(|e| KeyError::DecodeSpki(e.into()))?;
        SubjectPublicKeyInfoRef::validate_pem_label(label)
            .map_err(|e| KeyError::DecodeSpki(rsa::pkcs8::der::Error::from(e).into()))?;
        let bytes = document.as_bytes();
        let info = SubjectPublicKeyInfoRef::try_from(bytes).map_err(KeyError::DecodeSpki)?;
        match key_type(info.algorithm.oid)? {
            KeyType::Rsa => RsaPublicKey::from_public_key_der(bytes)
                .map(Self::Rsa)
                .map_err(KeyError::DecodeSpki),
            KeyType::Ed25519 => {
                <VerifyingKey as ed_pkcs8::DecodePublicKey>::from_public_key_der(bytes)
                    .map(Self::Ed25519)
                    .map_err(KeyError::Ed25519DecodeSpki)
            },
        }
    }

    pub fn from_jwk(jwk: &Jwk) -> Result<Self, KeyError> {
        let public = match (jwk.kty.as_str(), jwk.crv.as_deref()) {
            ("RSA", None) => {
                let n = BigUint::from_bytes_be(&jwk_member(jwk, "n", jwk.n.as_deref())?);
                let e = BigUint::from_bytes_be(&jwk_member(jwk, "e", jwk.e.as_deref())?);
                RsaPublicKey::new(n, e)
                    .map(Self::Rsa)
                    .map_err(|source| KeyError::JwkRsa {
                        kid: jwk.kid.clone(),
                        source,
                    })?
            },
            ("OKP", Some("Ed25519")) => {
                let x = jwk_member(jwk, "x", jwk.x.as_deref())?;
                let bytes = <[u8; 32]>::try_from(x.as_slice()).map_err(|source| {
                    KeyError::JwkEd25519Length {
                        kid: jwk.kid.clone(),
                        len: x.len(),
                        source,
                    }
                })?;
                VerifyingKey::from_bytes(&bytes)
                    .map(Self::Ed25519)
                    .map_err(|source| KeyError::JwkEd25519 {
                        kid: jwk.kid.clone(),
                        source,
                    })?
            },
            _ => {
                return Err(KeyError::UnsupportedJwk {
                    kid: jwk.kid.clone(),
                    kty: jwk.kty.clone(),
                });
            },
        };
        if jwk.alg != public.algorithm().as_str() {
            return Err(KeyError::JwkAlgorithmMismatch {
                kid: jwk.kid.clone(),
                alg: jwk.alg.clone(),
            });
        }
        Ok(public)
    }

    pub fn to_spki_pem(&self) -> Result<String, KeyError> {
        match self {
            Self::Rsa(key) => key
                .to_public_key_pem(LineEnding::LF)
                .map_err(KeyError::EncodeSpki),
            Self::Ed25519(key) => ed_pkcs8::EncodePublicKey::to_public_key_pem(key, LineEnding::LF)
                .map_err(KeyError::Ed25519EncodeSpki),
        }
    }

    pub fn kid(&self) -> Result<String, KeyError> {
        let der = match self {
            Self::Rsa(key) => key
                .to_public_key_der()
                .map_err(KeyError::EncodeSpki)?
                .as_bytes()
                .to_vec(),
            Self::Ed25519(key) => ed_pkcs8::EncodePublicKey::to_public_key_der(key)
                .map_err(KeyError::Ed25519EncodeSpki)?
                .to_vec(),
        };
        Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(&der)))
    }

    #[must_use]
    pub const fn algorithm(&self) -> SigningAlgorithm {
        match self {
            Self::Rsa(_) => SigningAlgorithm::Rs256,
            Self::Ed25519(_) => SigningAlgorithm::EdDsa,
        }
    }

    pub fn jwk(&self) -> Result<Jwk, KeyError> {
        Ok(self.jwk_with_kid(self.kid()?))
    }

    pub(crate) fn jwk_with_kid(&self, kid: String) -> Jwk {
        match self {
            Self::Rsa(key) => Jwk::from_rsa_public_key(key, kid),
            Self::Ed25519(key) => Jwk::from_ed25519_public_key(key, kid),
        }
    }

    #[must_use]
    pub fn decoding_key(&self) -> DecodingKey {
        match self {
            Self::Rsa(key) => {
                DecodingKey::from_rsa_raw_components(&key.n().to_bytes_be(), &key.e().to_bytes_be())
            },
            Self::Ed25519(key) => DecodingKey::from_ed_der(key.as_bytes()),
        }
    }
}

fn jwk_member(jwk: &Jwk, member: &'static str, value: Option<&str>) -> Result<Vec<u8>, KeyError> {
    let value = value.ok_or_else(|| KeyError::JwkMemberMissing {
        kid: jwk.kid.clone(),
        member,
    })?;
    URL_SAFE_NO_PAD
        .decode(value)
        .map_err(|source| KeyError::JwkMemberEncoding {
            kid: jwk.kid.clone(),
            member,
            source,
        })
}
