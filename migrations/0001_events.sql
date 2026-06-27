-- IdeaPot event ledger — full DDL (Story 1.3a).
-- Convention: NNNN_name.sql sequential, never timestamp-prefixed.
--
-- Design notes:
--   • payload BYTEA — canonical bytes (Pattern-2 hash-once discipline).
--     Verification re-reads stored bytes; never re-serialize to verify.
--   • metadata JSONB — human-readable / deserializable form (not hashed).
--   • sequence_number BIGSERIAL — surrogate row PK, hash-excluded per arch line 579.
--   • stream_version — per-stream monotonic sequence; ordering key (never recorded_at).
--   • event_hash / prev_hash — per-aggregate-stream hash-chain (Pattern-2).
--   • command_id — client/edge-minted idempotency key (Pattern-4).
--   • schema_version — future upcaster field (D13); machinery deferred, field ships now.
--   • actor_kind / actor_id — who caused this event ('Agent'|'Human'|'System').

CREATE TABLE IF NOT EXISTS events (
    sequence_number BIGSERIAL       PRIMARY KEY,
    stream_id       UUID            NOT NULL,
    stream_version  BIGINT          NOT NULL,
    schema_version  INTEGER         NOT NULL DEFAULT 1,
    event_type      TEXT            NOT NULL,
    command_id      UUID            NOT NULL,
    actor_kind      TEXT            NOT NULL,   -- 'Agent' | 'Human' | 'System'
    actor_id        TEXT            NOT NULL,
    payload         BYTEA           NOT NULL,   -- canonical bytes (hash-once)
    metadata        JSONB           NOT NULL DEFAULT '{}',
    event_hash      BYTEA           NOT NULL,
    prev_hash       BYTEA           NOT NULL,
    recorded_at     TIMESTAMPTZ     NOT NULL,
    UNIQUE (stream_id, stream_version),
    CHECK (length(event_hash) = 32 AND length(prev_hash) = 32)
);

CREATE INDEX IF NOT EXISTS idx_events_stream_id
    ON events (stream_id, stream_version);
