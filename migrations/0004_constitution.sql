-- IdeaPot content-addressed constitution store (Story 2.3).
-- Convention: NNNN_name.sql sequential, never timestamp-prefixed.
--
-- Design notes:
--   • constitution_hash TEXT — lowercase hex sha256(canonicalize(&Constitution)).
--   • payload BYTEA — canonical Constitution bytes (Pattern-2 hash-once discipline).
--     Verification re-reads stored bytes and compares sha256(payload), never
--     re-serializes to verify.
--   • metadata JSONB — adapter reconstruction aid, not hashed.

CREATE TABLE IF NOT EXISTS constitution_store (
    constitution_hash TEXT  PRIMARY KEY,
    payload           BYTEA NOT NULL,
    metadata          JSONB NOT NULL DEFAULT '{}',
    inserted_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (char_length(constitution_hash) = 64),
    CHECK (constitution_hash ~ '^[0-9a-f]{64}$'),
    CHECK (length(payload) > 0)
);
