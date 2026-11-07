// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Framing shared by the client relay conformance scenarios' digest oracles.
//! It is written out here, not borrowed from the production digest helper, so
//! the scenarios keep an independent expectation of the command digest bytes.
use ideapot_kernel::sha2::{Digest, Sha256};

/// A `u64` big-endian byte-length prefix, then the text bytes.
pub(super) fn lp(hasher: &mut Sha256, text: &str) {
    hasher.update((text.len() as u64).to_be_bytes());
    hasher.update(text.as_bytes());
}
