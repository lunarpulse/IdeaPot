-- IdeaPot processed-commands idempotency table (Story 1.3a, Pattern-4).
--
-- Belt-and-suspenders idempotency:
--   1. PRIMARY KEY (stream_id, command_id) → DB-level UNIQUE constraint.
--      Catches the TOCTOU race of two concurrent redeliveries of the same command.
--   2. In-transaction check in the adapter (before INSERT) → catches the common
--      case without relying on the constraint to raise an error.
--
-- sequence_number references events(sequence_number) — links back to the first
-- (and only) event produced by this command.

CREATE TABLE IF NOT EXISTS processed_commands (
    stream_id       UUID        NOT NULL,
    command_id      UUID        NOT NULL,
    sequence_number BIGINT      NOT NULL REFERENCES events(sequence_number),
    processed_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (stream_id, command_id)
);
