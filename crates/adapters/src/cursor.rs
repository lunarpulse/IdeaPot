// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Existing CURSOR_KEY AEAD format: random nonce followed by encrypted i64.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use ideapot_application::ports::{CursorTokenPort, PortError};
use ideapot_kernel::LedgerPosition;
use rand::{rngs::OsRng, RngCore};

#[derive(Clone)]
pub struct ChaChaCursorToken {
    key: [u8; 32],
}

impl ChaChaCursorToken {
    pub fn new(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let bytes = hex::decode(std::env::var("CURSOR_KEY")?)?;
        let key = bytes
            .try_into()
            .map_err(|_| "CURSOR_KEY must contain exactly 32 bytes encoded as hex")?;
        Ok(Self::new(key))
    }
}

fn invalid() -> PortError {
    PortError::Denied
}

impl CursorTokenPort for ChaChaCursorToken {
    fn encode(&self, position: LedgerPosition) -> Result<String, PortError> {
        let position = i64::try_from(position.0).map_err(|_| invalid())?;
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce), position.to_be_bytes().as_slice())
            .map_err(|_| PortError::Unavailable("cursor encryption failed".to_owned()))?;
        let mut token = Vec::with_capacity(36);
        token.extend_from_slice(&nonce);
        token.extend_from_slice(&ciphertext);
        Ok(URL_SAFE_NO_PAD.encode(token))
    }

    fn decode(&self, token: &str) -> Result<LedgerPosition, PortError> {
        let bytes = URL_SAFE_NO_PAD.decode(token).map_err(|_| invalid())?;
        if bytes.len() != 36 {
            return Err(invalid());
        }
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&bytes[..12]), &bytes[12..])
            .map_err(|_| invalid())?;
        let value = i64::from_be_bytes(plaintext.try_into().map_err(|_| invalid())?);
        LedgerPosition::try_from(value).map_err(|_| invalid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_cursor_round_trip_and_authentication() {
        let codec = ChaChaCursorToken::new([7; 32]);
        let token = codec.encode(LedgerPosition(42)).unwrap();
        assert_eq!(codec.decode(&token).unwrap(), LedgerPosition(42));
        assert_ne!(token, codec.encode(LedgerPosition(42)).unwrap());
        assert!(token.parse::<u64>().is_err());
        assert!(ChaChaCursorToken::new([8; 32]).decode(&token).is_err());
        let mut damaged = token.into_bytes();
        damaged[0] = if damaged[0] == b'A' { b'B' } else { b'A' };
        assert!(codec
            .decode(std::str::from_utf8(&damaged).unwrap())
            .is_err());
        assert!(codec.decode("42").is_err());
    }
}
