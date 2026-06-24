-- IdeaPot event ledger DDL (skeletal — Story 1.3a owns the full query bodies)
-- Convention: NNNN_name.sql sequential, never timestamp-prefixed.

CREATE TABLE IF NOT EXISTS events (
    sequence_number BIGSERIAL PRIMARY KEY,
    stream_id       UUID         NOT NULL,
    stream_version  BIGINT       NOT NULL,
    event_type      TEXT         NOT NULL,
    payload         JSONB        NOT NULL,
    metadata        JSONB        NOT NULL DEFAULT '{}',
    recorded_at     TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    UNIQUE (stream_id, stream_version)
);

CREATE INDEX IF NOT EXISTS idx_events_stream_id ON events (stream_id, stream_version);
