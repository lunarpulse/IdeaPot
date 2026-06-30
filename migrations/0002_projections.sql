-- Disposable projection tables (D20 — drop & rebuild from events, never migrated).
-- Convention: NNNN_name.sql sequential, never timestamp-prefixed.
--
-- Gap-fill note: 0002 was reserved by architecture.md (line 507) for projections.
-- 0003_processed_commands.sql shipped first (Story 1.3a). This is NOT out-of-order —
-- the architecture planned 0001 → 0002 → 0003. Since no production database exists,
-- fresh databases run all migrations in numeric order (0001, 0002, 0003) correctly.
--
-- These tables are a CACHE of the event ledger. On a projection schema change:
--   1. Bump reducer_version in application/projections/mod.rs
--   2. DROP these tables
--   3. Rebuild from events
-- NEVER run a data migration on projection tables.

CREATE TABLE IF NOT EXISTS comment_thread_summaries (
    stream_id        UUID        PRIMARY KEY,
    comment_count    BIGINT      NOT NULL DEFAULT 0,
    last_recorded_at BIGINT,     -- Unix epoch millis, NULL if no events
    author_ids       TEXT[]      NOT NULL DEFAULT '{}',  -- sorted array for determinism
    reducer_version  INTEGER     NOT NULL,
    rebuilt_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
