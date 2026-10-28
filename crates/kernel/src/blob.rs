//! Binary-original reference values shared by every layer.
//!
//! A [`BlobRef`] names stored bytes by an edge-issued key (UUIDv7 from the
//! `IdPort`), their SHA-256 content digest and exact byte length. The digest is
//! the lowercase 64-character hex SHA-256 of the bytes — never an S3 ETag.

use crate::canonical::{CanonicalEncode, CanonicalEncoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use uuid::Uuid;

/// Storage key for one binary original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlobKey(pub Uuid);

impl fmt::Display for BlobKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

impl CanonicalEncode for BlobKey {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        self.0.encode(enc);
    }
}

/// SHA-256 digest of binary content.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentDigest([u8; 32]);

/// The text is not 64 lowercase hex characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidContentDigest;

impl fmt::Display for InvalidContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("content digest must be 64 lowercase hex characters")
    }
}

impl std::error::Error for InvalidContentDigest {}

impl ContentDigest {
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// SHA-256 of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        Self(out)
    }

    /// Parses exactly 64 lowercase hex characters.
    pub fn parse(text: &str) -> Result<Self, InvalidContentDigest> {
        let bytes = text.as_bytes();
        if bytes.len() != 64 {
            return Err(InvalidContentDigest);
        }
        let mut out = [0u8; 32];
        for (slot, [high, low]) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *slot = (nibble(*high)? << 4) | nibble(*low)?;
        }
        Ok(Self(out))
    }
}

fn nibble(c: u8) -> Result<u8, InvalidContentDigest> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        _ => Err(InvalidContentDigest),
    }
}

impl fmt::Display for ContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut text = [0u8; 64];
        for ([high, low], byte) in text.as_chunks_mut::<2>().0.iter_mut().zip(self.0) {
            *high = HEX[usize::from(byte >> 4)];
            *low = HEX[usize::from(byte & 0x0f)];
        }
        // Only ASCII hex digits were written.
        f.write_str(core::str::from_utf8(&text).map_err(|_| fmt::Error)?)
    }
}

impl fmt::Debug for ContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentDigest({self})")
    }
}

impl std::str::FromStr for ContentDigest {
    type Err = InvalidContentDigest;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl Serialize for ContentDigest {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ContentDigest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str> as Deserialize>::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

impl CanonicalEncode for ContentDigest {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(&self.to_string());
    }
}

/// Reference to stored binary bytes: key, content digest and size in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlobRef {
    pub key: BlobKey,
    pub digest: ContentDigest,
    pub size_bytes: u64,
}

impl BlobRef {
    /// The reference `bytes` would have under `key`.
    pub fn of(key: BlobKey, bytes: &[u8]) -> Self {
        Self {
            key,
            digest: ContentDigest::of(bytes),
            size_bytes: bytes.len() as u64,
        }
    }

    /// Whether `bytes` have exactly this reference's digest and size.
    pub fn matches(&self, bytes: &[u8]) -> bool {
        self.size_bytes == bytes.len() as u64 && self.digest == ContentDigest::of(bytes)
    }
}

impl CanonicalEncode for BlobRef {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("digest", &self.digest);
        enc.field("key", &self.key);
        enc.field("size_bytes", &self.size_bytes);
        enc.finish_map();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::{CanonicalBytes, CanonicalEncoder};

    // SHA-256("abc"), FIPS 180-2 appendix B.1.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn canonical<T: CanonicalEncode>(value: &T) -> CanonicalBytes {
        let mut enc = CanonicalEncoder::new();
        value.encode(&mut enc);
        enc.finish()
    }

    #[test]
    fn digest_is_lowercase_sha256_hex_and_round_trips() {
        let digest = ContentDigest::of(b"abc");
        assert_eq!(digest.to_string(), ABC);
        assert_eq!(ContentDigest::parse(ABC), Ok(digest));
        assert_eq!(ABC.parse::<ContentDigest>(), Ok(digest));
        assert_eq!(
            serde_json::to_string(&digest).ok(),
            Some(format!("\"{ABC}\""))
        );
        assert_eq!(
            serde_json::from_str::<ContentDigest>(&format!("\"{ABC}\"")).ok(),
            Some(digest)
        );
    }

    #[test]
    fn digest_parse_rejects_uppercase_short_long_and_non_hex() {
        assert!(ContentDigest::parse(&ABC.to_uppercase()).is_err());
        assert!(ContentDigest::parse(&ABC[..63]).is_err());
        assert!(ContentDigest::parse(&format!("{ABC}0")).is_err());
        assert!(ContentDigest::parse(&ABC.replace('b', "g")).is_err());
        assert!(serde_json::from_str::<ContentDigest>("\"zz\"").is_err());
    }

    #[test]
    fn blob_ref_matches_only_identical_bytes_and_size() {
        let key = BlobKey(Uuid::from_u128(7));
        let reference = BlobRef::of(key, b"abc");
        assert_eq!(reference.size_bytes, 3);
        assert!(reference.matches(b"abc"));
        assert!(!reference.matches(b"abd"));
        assert!(!BlobRef {
            size_bytes: 4,
            ..reference
        }
        .matches(b"abc"));
    }

    #[test]
    fn blob_ref_serde_and_canonical_forms_are_stable() {
        let reference = BlobRef::of(BlobKey(Uuid::from_u128(7)), b"abc");
        let json = serde_json::to_string(&reference).unwrap_or_default();
        assert_eq!(
            json,
            format!(
                "{{\"key\":\"00000000-0000-0000-0000-000000000007\",\"digest\":\"{ABC}\",\"size_bytes\":3}}"
            )
        );
        assert_eq!(serde_json::from_str::<BlobRef>(&json).ok(), Some(reference));
        let mut expected = CanonicalEncoder::new();
        expected.begin_map();
        expected.field("digest", &ABC.to_owned());
        expected.field("key", &Uuid::from_u128(7));
        expected.field("size_bytes", &3_u64);
        expected.finish_map();
        assert_eq!(canonical(&reference), expected.finish());
    }
}
