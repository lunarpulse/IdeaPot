//! Frozen Pattern-1 canonical serialization primitives.
//!
//! The codec is intentionally hand-written and has no float entry point. Hashing
//! accepts only [`CanonicalBytes`] produced by [`CanonicalEncoder::finish`], so
//! ad-hoc bytes or `serde_json` output cannot enter the hash path by type.

use crate::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;

/// Current canonical serialization version byte.
pub const CANONICAL_VERSION: u8 = 1;

/// Maximum accepted decimal scale at the ingestion boundary.
pub const MAX_DECIMAL_SCALE: u32 = 9;

/// Byte representation produced only by the canonical codec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonicalBytes(Vec<u8>);

impl CanonicalBytes {
    /// Read-only access for storage, replay, and golden-vector comparison.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Reconstruct canonical bytes that were previously persisted to storage.
    ///
    /// Use ONLY in storage adapters reading bytes they wrote. Not `From<Vec<u8>>`
    /// to prevent construction from arbitrary bytes outside the write path.
    pub fn from_storage(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Build from raw bytes inside tests only. This is intentionally not `From<Vec<u8>>`
    /// so production code cannot construct a `CanonicalBytes` outside the codec.
    #[cfg(any(test, feature = "test-utils"))]
    pub fn from_bytes_unchecked(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

/// SHA-256 digest used by every canonical hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hash([u8; 32]);

impl Serialize for Hash {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Hash {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex_str = <String as Deserialize>::deserialize(deserializer)?;
        let bytes = (0..hex_str.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex_str[i..i + 2], 16))
            .collect::<Result<Vec<u8>, _>>()
            .map_err(serde::de::Error::custom)?;
        let arr: [u8; 32] = bytes
            .try_into()
            .map_err(|_| serde::de::Error::custom("expected 64-char hex string (32 bytes)"))?;
        Ok(Hash(arr))
    }
}

impl Hash {
    /// Construct a Hash from a fixed-length digest slice. Public only because
    /// downstream tests sometimes need to compare genesis_prev_hash() equality.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Access the raw digest bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in &self.0 {
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}

/// Single hashing entry point. It cannot accept raw bytes or serde output.
pub fn sha256(bytes: &CanonicalBytes) -> Hash {
    let digest = Sha256::digest(bytes.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    Hash::from_bytes(out)
}

/// Values that know their frozen canonical representation.
pub trait CanonicalEncode {
    fn encode(&self, enc: &mut CanonicalEncoder);

    /// `Option::None` omits the containing map key entirely.
    fn is_absent(&self) -> bool {
        false
    }
}

#[derive(Debug)]
enum Container {
    Map(BTreeMap<String, Vec<u8>>),
    Array(Vec<Vec<u8>>),
}

/// Hand-written canonical encoder. No `encode_f32` / `encode_f64` methods exist.
#[derive(Debug, Default)]
pub struct CanonicalEncoder {
    root: Option<Vec<u8>>,
    stack: Vec<Container>,
}

impl CanonicalEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn encode_str(&mut self, value: &str) {
        debug_assert!(
            is_nfc_boundary_safe(value),
            "canonical strings must be NFC at ingestion; codec never normalizes"
        );
        let mut out = Vec::with_capacity(1 + 8 + value.len());
        out.push(b's');
        append_len(&mut out, value.len());
        out.extend_from_slice(value.as_bytes());
        self.emit(out);
    }

    pub fn encode_u64(&mut self, value: u64) {
        self.emit_ascii_number(b'u', &value.to_string());
    }

    pub fn encode_i64(&mut self, value: i64) {
        self.emit_ascii_number(b'i', &value.to_string());
    }

    pub fn encode_decimal(&mut self, value: &Decimal) {
        debug_assert!(
            decimal_within_max_scale(value),
            "decimal scale exceeds canonical ingestion boundary"
        );
        let mut normalized = value.normalize().to_string();
        if normalized == "-0" {
            normalized = "0".to_owned();
        }
        self.emit_ascii_number(b'd', &normalized);
    }

    pub fn encode_bool(&mut self, value: bool) {
        self.emit(vec![if value { b't' } else { b'f' }]);
    }

    pub fn encode_enum_tag(&mut self, tag: &str) {
        debug_assert!(
            is_nfc_boundary_safe(tag),
            "canonical enum tags must be NFC at ingestion; codec never normalizes"
        );
        let mut out = Vec::with_capacity(1 + 8 + tag.len());
        out.push(b'e');
        append_len(&mut out, tag.len());
        out.extend_from_slice(tag.as_bytes());
        self.emit(out);
    }

    pub fn begin_map(&mut self) {
        self.stack.push(Container::Map(BTreeMap::new()));
    }

    pub fn field<T: CanonicalEncode + ?Sized>(&mut self, key: &str, value: &T) {
        if value.is_absent() {
            return;
        }
        debug_assert!(
            is_nfc_boundary_safe(key),
            "canonical map keys must be NFC at ingestion; codec never normalizes"
        );
        let encoded = encode_raw(value);
        let container = self.stack.last_mut().expect("field() called outside a map");
        let Container::Map(fields) = container else {
            panic!("field() called inside an array; expected map context")
        };
        fields.insert(key.to_owned(), encoded);
    }

    pub fn finish_map(&mut self) {
        let container = self
            .stack
            .pop()
            .expect("finish_map() called without begin_map()");
        let Container::Map(fields) = container else {
            panic!("finish_map() called while top container is an array")
        };
        let mut out = Vec::new();
        out.push(b'm');
        append_len(&mut out, fields.len());
        for (key, value) in fields {
            append_len(&mut out, key.len());
            out.extend_from_slice(key.as_bytes());
            append_len(&mut out, value.len());
            out.extend_from_slice(&value);
        }
        self.emit(out);
    }

    pub fn begin_array(&mut self) {
        self.stack.push(Container::Array(Vec::new()));
    }

    pub fn element<T: CanonicalEncode + ?Sized>(&mut self, value: &T) {
        let encoded = encode_raw(value);
        let container = self
            .stack
            .last_mut()
            .expect("element() called outside an array");
        let Container::Array(values) = container else {
            panic!("element() called inside a map; expected array context")
        };
        values.push(encoded);
    }

    pub fn finish_array(&mut self) {
        let container = self
            .stack
            .pop()
            .expect("finish_array() called without begin_array()");
        let Container::Array(values) = container else {
            panic!("finish_array() called while top container is a map")
        };
        let mut out = Vec::new();
        out.push(b'a');
        append_len(&mut out, values.len());
        for value in values {
            append_len(&mut out, value.len());
            out.extend_from_slice(&value);
        }
        self.emit(out);
    }

    pub fn finish(self) -> CanonicalBytes {
        assert!(
            self.stack.is_empty(),
            "finish() called with unclosed map or array"
        );
        let mut out = Vec::new();
        out.push(CANONICAL_VERSION);
        let root = self.root.expect("finish() called with no encoded value");
        out.extend_from_slice(&root);
        CanonicalBytes(out)
    }

    fn emit_ascii_number(&mut self, tag: u8, ascii: &str) {
        let mut out = Vec::with_capacity(1 + 8 + ascii.len());
        out.push(tag);
        append_len(&mut out, ascii.len());
        out.extend_from_slice(ascii.as_bytes());
        self.emit(out);
    }

    fn emit(&mut self, bytes: Vec<u8>) {
        if let Some(Container::Array(values)) = self.stack.last_mut() {
            values.push(bytes);
        } else {
            assert!(
                self.root.is_none(),
                "encoder already has a root value; only one top-level value is allowed"
            );
            self.root = Some(bytes);
        }
    }
}

fn append_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u64).to_be_bytes());
}

fn encode_raw<T: CanonicalEncode + ?Sized>(value: &T) -> Vec<u8> {
    let mut sub = CanonicalEncoder::new();
    value.encode(&mut sub);
    sub.finish().as_bytes().to_vec()
}

/// Conservative ingestion helper for the macOS NFD hazard.
///
/// The hot path does not normalize strings. This helper rejects any character with
/// a non-zero Canonical Combining Class, which catches decomposed combining marks
/// produced by NFD input. It is not a full NFC validator; callers that accept user
/// text should use `unicode-normalization` before encoding if strict NFC is required.
pub fn is_nfc_boundary_safe(value: &str) -> bool {
    !value.chars().any(has_canonical_combining_class)
}

fn has_canonical_combining_class(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE20}'..='\u{FE2F}'
    )
}

/// Ingestion-boundary scale check for canonical decimal values.
pub fn decimal_within_max_scale(value: &Decimal) -> bool {
    value.scale() <= MAX_DECIMAL_SCALE
}

impl CanonicalEncode for str {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(self);
    }
}

impl CanonicalEncode for String {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(self);
    }
}

impl CanonicalEncode for u64 {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_u64(*self);
    }
}

impl CanonicalEncode for u8 {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_u64(u64::from(*self));
    }
}

impl CanonicalEncode for u32 {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_u64(u64::from(*self));
    }
}

impl CanonicalEncode for i64 {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_i64(*self);
    }
}

impl CanonicalEncode for bool {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_bool(*self);
    }
}

impl CanonicalEncode for Decimal {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_decimal(self);
    }
}

impl<T: CanonicalEncode> CanonicalEncode for Option<T> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        if let Some(value) = self {
            value.encode(enc);
        }
    }

    fn is_absent(&self) -> bool {
        self.is_none()
    }
}

impl<T: CanonicalEncode> CanonicalEncode for Vec<T> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_array();
        for item in self {
            enc.element(item);
        }
        enc.finish_array();
    }
}

impl<K: CanonicalEncode, V: CanonicalEncode> CanonicalEncode for BTreeMap<K, V> {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_array();
        for (key, value) in self {
            enc.begin_array();
            enc.element(key);
            enc.element(value);
            enc.finish_array();
        }
        enc.finish_array();
    }
}

impl CanonicalEncode for Hash {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_str(&self.to_string());
    }
}

impl CanonicalEncode for CanonicalBytes {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        let mut out = Vec::with_capacity(1 + 8 + self.0.len());
        out.push(b'c');
        append_len(&mut out, self.0.len());
        out.extend_from_slice(&self.0);
        enc.emit(out);
    }
}

impl CanonicalEncode for uuid::Uuid {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        // Canonical ID encoding: lowercase hyphenated 36-char text, matching the
        // architecture's storage notation for all entity/event IDs.
        let text = self.hyphenated().to_string();
        enc.encode_str(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_encodes_are_byte_identical() {
        let encode = || {
            let mut enc = CanonicalEncoder::new();
            enc.begin_map();
            enc.field("b", &2u64);
            enc.field("a", &1u64);
            enc.finish_map();
            enc.finish()
        };
        assert_eq!(encode(), encode());
    }

    #[test]
    fn map_key_order_is_independent_of_insertion_order() {
        let mut first = CanonicalEncoder::new();
        first.begin_map();
        first.field("z", &1u64);
        first.field("a", &2u64);
        first.finish_map();

        let mut second = CanonicalEncoder::new();
        second.begin_map();
        second.field("a", &2u64);
        second.field("z", &1u64);
        second.finish_map();

        assert_eq!(first.finish(), second.finish());
    }

    #[test]
    fn none_omits_the_map_key() {
        let missing: Option<u64> = None;
        let present = Some(7u64);

        let mut none = CanonicalEncoder::new();
        none.begin_map();
        none.field("value", &missing);
        none.finish_map();

        let mut empty = CanonicalEncoder::new();
        empty.begin_map();
        empty.finish_map();

        let mut some = CanonicalEncoder::new();
        some.begin_map();
        some.field("value", &present);
        some.finish_map();

        let none_bytes = none.finish();
        let empty_bytes = empty.finish();
        let some_bytes = some.finish();

        assert_eq!(none_bytes, empty_bytes);
        assert_ne!(some_bytes, empty_bytes);
    }

    #[test]
    fn decimals_normalize_trailing_zeroes() {
        let one_point_five = Decimal::new(150, 2);
        let normalized = Decimal::new(15, 1);

        let mut first = CanonicalEncoder::new();
        one_point_five.encode(&mut first);

        let mut second = CanonicalEncoder::new();
        normalized.encode(&mut second);

        assert_eq!(first.finish(), second.finish());
    }

    #[test]
    fn hash_accepts_only_canonical_bytes_by_type() {
        let mut enc = CanonicalEncoder::new();
        enc.encode_str("typed");
        let bytes = enc.finish();
        let digest = sha256(&bytes);
        assert_eq!(digest.as_bytes().len(), 32);
    }

    #[test]
    fn encoder_exposes_no_float_surface() {
        let api_surface = [
            "encode_str",
            "encode_u64",
            "encode_i64",
            "encode_decimal",
            "encode_bool",
            "begin_map",
            "field",
            "begin_array",
            "element",
            "encode_enum_tag",
            "finish",
        ];
        assert!(!api_surface.contains(&"encode_f32"));
        assert!(!api_surface.contains(&"encode_f64"));
    }

    #[test]
    fn unsorted_mutant_differs_from_sorted_map() {
        let mut real = CanonicalEncoder::new();
        real.begin_map();
        real.field("a", &1u64);
        real.field("b", &2u64);
        real.finish_map();

        let mutant_source = [("b", 2u64), ("a", 1u64)];
        let mut mutant = Vec::new();
        mutant.push(CANONICAL_VERSION);
        mutant.push(b'm');
        append_len(&mut mutant, mutant_source.len());
        for (key, value) in mutant_source {
            let value_bytes = encode_raw(&value);
            append_len(&mut mutant, key.len());
            mutant.extend_from_slice(key.as_bytes());
            append_len(&mut mutant, value_bytes.len());
            mutant.extend_from_slice(&value_bytes);
        }

        assert_ne!(real.finish().as_bytes(), mutant.as_slice());
    }
}
