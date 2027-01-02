//! The deployment's token signing key and the algorithm it signs with.
//!
//! A [`TokenSigningKey`] is an RSA key, which signs RS256, or an Ed25519 key,
//! which signs `EdDSA`: the algorithm is a property of the key, never chosen
//! separately. A PKCS#8 PEM is decoded by its `AlgorithmIdentifier` OID (see
//! [`crate::keys::token_public_key`]), so a key of any other type is refused
//! rather than misread.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs;
use std::path::Path;

use ed25519_dalek::{SigningKey as Ed25519SigningKey, pkcs8 as ed_pkcs8};
use jsonwebtoken::{Algorithm, EncodingKey};
use rand::rngs::SysRng;
use rsa::pkcs1::EncodeRsaPrivateKey;
use rsa::pkcs8::der::pem::PemLabel;
use rsa::pkcs8::{
    DecodePrivateKey, EncodePrivateKey, LineEnding, PrivateKeyInfoRef, SecretDocument,
};
use rsa::{PrivateKey as RsaPrivateKey, PublicKey as RsaPublicKey};

use crate::keys::token_public_key::{KeyType, TokenPublicKey, key_type};
use crate::keys::{EDDSA, Jwk, Jwks, KeyError, RS256};

const RSA_BITS: usize = 2048;

/// The JWS algorithm a token key signs with, fixed by the key's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SigningAlgorithm {
    Rs256,
    EdDsa,
}

impl SigningAlgorithm {
    #[must_use]
    pub const fn jwt(self) -> Algorithm {
        match self {
            Self::Rs256 => Algorithm::RS256,
            Self::EdDsa => Algorithm::EdDSA,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rs256 => RS256,
            Self::EdDsa => EDDSA,
        }
    }
}

impl From<SigningAlgorithm> for Algorithm {
    fn from(algorithm: SigningAlgorithm) -> Self {
        algorithm.jwt()
    }
}

/// The private token key: RSA (RS256) or Ed25519 (`EdDSA`), with its `kid`.
#[derive(Clone)]
pub enum TokenSigningKey {
    Rsa(RsaKeyPair),
    Ed25519(Ed25519KeyPair),
}

#[derive(Clone)]
pub struct RsaKeyPair {
    private_key: Box<RsaPrivateKey>,
    public_key: RsaPublicKey,
    kid: String,
}

#[derive(Clone)]
pub struct Ed25519KeyPair {
    signing_key: Ed25519SigningKey,
    kid: String,
}

impl std::fmt::Debug for TokenSigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenSigningKey")
            .field("algorithm", &self.algorithm())
            .field("kid", &self.kid())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for RsaKeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RsaKeyPair")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Ed25519KeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ed25519KeyPair")
            .field("kid", &self.kid)
            .finish_non_exhaustive()
    }
}

impl TokenSigningKey {
    pub fn generate_ed25519() -> Result<Self, KeyError> {
        let seed: [u8; 32] = rand::random();
        Self::from_ed25519(Ed25519SigningKey::from_bytes(&seed))
    }

    pub fn generate_rsa() -> Result<Self, KeyError> {
        let mut rng = SysRng;
        let private_key = RsaPrivateKey::new(&mut rng, RSA_BITS).map_err(KeyError::Generation)?;
        Self::from_rsa(private_key)
    }

    pub fn from_pkcs8_pem(pem: &str) -> Result<Self, KeyError> {
        let (label, document) =
            SecretDocument::from_pem(pem).map_err(|e| KeyError::Decode(e.into()))?;
        PrivateKeyInfoRef::validate_pem_label(label)
            .map_err(|e| KeyError::Decode(rsa::pkcs8::der::Error::from(e).into()))?;
        let bytes = document.as_bytes();
        let info = PrivateKeyInfoRef::try_from(bytes).map_err(KeyError::Decode)?;
        match key_type(info.algorithm.oid)? {
            KeyType::Rsa => {
                Self::from_rsa(RsaPrivateKey::from_pkcs8_der(bytes).map_err(KeyError::Decode)?)
            },
            KeyType::Ed25519 => Self::from_ed25519(
                <Ed25519SigningKey as ed_pkcs8::DecodePrivateKey>::from_pkcs8_der(bytes)
                    .map_err(KeyError::Ed25519Decode)?,
            ),
        }
    }

    pub fn load_from_pem_file(path: &Path) -> Result<Self, KeyError> {
        let pem = fs::read_to_string(path).map_err(|source| KeyError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_pkcs8_pem(&pem)
    }

    pub fn to_pkcs8_pem(&self) -> Result<String, KeyError> {
        match self {
            Self::Rsa(pair) => pair
                .private_key
                .to_pkcs8_pem(LineEnding::LF)
                .map(|s| s.to_string())
                .map_err(KeyError::Encode),
            Self::Ed25519(pair) => {
                ed_pkcs8::EncodePrivateKey::to_pkcs8_pem(&pair.signing_key, LineEnding::LF)
                    .map(|s| s.to_string())
                    .map_err(KeyError::Ed25519Encode)
            },
        }
    }

    pub fn write_pem_file(&self, path: &Path) -> Result<(), KeyError> {
        let pem = self.to_pkcs8_pem()?;
        systemprompt_config::write_private_atomic(path, pem.as_bytes()).map_err(|source| {
            KeyError::Io {
                path: path.display().to_string(),
                source,
            }
        })
    }

    #[must_use]
    pub fn public_key(&self) -> TokenPublicKey {
        match self {
            Self::Rsa(pair) => TokenPublicKey::Rsa(pair.public_key.clone()),
            Self::Ed25519(pair) => TokenPublicKey::Ed25519(pair.signing_key.verifying_key()),
        }
    }

    pub fn public_key_pem(&self) -> Result<String, KeyError> {
        self.public_key().to_spki_pem()
    }

    #[must_use]
    pub fn kid(&self) -> &str {
        match self {
            Self::Rsa(pair) => &pair.kid,
            Self::Ed25519(pair) => &pair.kid,
        }
    }

    #[must_use]
    pub const fn algorithm(&self) -> SigningAlgorithm {
        match self {
            Self::Rsa(_) => SigningAlgorithm::Rs256,
            Self::Ed25519(_) => SigningAlgorithm::EdDsa,
        }
    }

    #[must_use]
    pub fn jwk(&self) -> Jwk {
        self.public_key().jwk_with_kid(self.kid().to_owned())
    }

    #[must_use]
    pub fn jwks(&self) -> Jwks {
        Jwks {
            keys: vec![self.jwk()],
        }
    }

    pub fn encoding_key(&self) -> Result<EncodingKey, KeyError> {
        match self {
            Self::Rsa(pair) => {
                let der = pair
                    .private_key
                    .to_pkcs1_der()
                    .map_err(KeyError::Pkcs1Encode)?;
                Ok(EncodingKey::from_rsa_der(der.as_bytes()))
            },
            Self::Ed25519(pair) => {
                let der = ed_pkcs8::EncodePrivateKey::to_pkcs8_der(&pair.signing_key)
                    .map_err(KeyError::Ed25519Encode)?;
                Ok(EncodingKey::from_ed_der(der.as_bytes()))
            },
        }
    }

    fn from_rsa(private_key: RsaPrivateKey) -> Result<Self, KeyError> {
        let public_key = RsaPublicKey::from(&private_key);
        let kid = TokenPublicKey::Rsa(public_key.clone()).kid()?;
        Ok(Self::Rsa(RsaKeyPair {
            private_key: Box::new(private_key),
            public_key,
            kid,
        }))
    }

    fn from_ed25519(signing_key: Ed25519SigningKey) -> Result<Self, KeyError> {
        let kid = TokenPublicKey::Ed25519(signing_key.verifying_key()).kid()?;
        Ok(Self::Ed25519(Ed25519KeyPair { signing_key, kid }))
    }
}
