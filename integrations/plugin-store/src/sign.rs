//! The signature check of a package: ed25519 in the minisign format, with `minisign-verify`.
//!
//! Only signatures of the "prehashed" kind (`ED`, BLAKE2b-512 of the file) are accepted. This is the normal kind of
//! `minisign -S`. The public key of the store is not in the repository: the app gets it as a parameter.

use crate::error::StoreError;
use minisign_verify::{Error, PublicKey as Key, Signature};

/// The public key of the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(Key);

impl PublicKey {
    /// Reads a key: the base64 line of a `minisign.pub` file, or all of the file.
    pub fn parse(text: &str) -> Result<PublicKey, StoreError> {
        let text = text.trim();
        let key = if text.lines().count() >= 2 {
            Key::decode(text)
        } else {
            Key::from_base64(text)
        };
        key.map(PublicKey)
            .map_err(|e| StoreError::new("key", format!("The public key is not correct: {e}")))
    }
}

/// Checks the minisign signature `signature` (the text of a `.minisig` file) of `data`.
///
/// Gives the code `signature` for a missing or wrong signature and `key` for a signature of another key.
pub fn verify(key: &PublicKey, data: &[u8], signature: &str) -> Result<(), StoreError> {
    if signature.trim().is_empty() {
        return Err(StoreError::new("signature", "The package is not signed."));
    }
    let sig = Signature::decode(signature)
        .map_err(|e| StoreError::new("signature", format!("The signature is not correct: {e}")))?;
    key.0.verify(data, &sig, false).map_err(|e| match e {
        Error::UnexpectedKeyId => StoreError::new(
            "key",
            "The package is signed with another key than the store key.",
        ),
        e => StoreError::new("signature", format!("The signature does not agree: {e}")),
    })
}
