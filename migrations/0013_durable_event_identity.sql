-- Story 2.2: durable event identity + AD-7 causation envelope columns.
-- Added nullable here; the Rust-side one-shot backfill in pg::migrate() fills
-- them for legacy rows and then applies NOT NULL and the UNIQUE index (sqlx
-- migrations are SQL-only, so the data step lives in Rust under the migration
-- advisory lock).
ALTER TABLE events ADD COLUMN IF NOT EXISTS event_id TEXT;
ALTER TABLE events ADD COLUMN IF NOT EXISTS causation_id TEXT;
ALTER TABLE events ADD COLUMN IF NOT EXISTS correlation_id TEXT;
