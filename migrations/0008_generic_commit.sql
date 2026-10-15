-- Generalize OpenTopic's initial idempotency record for arbitrary atomic batches.
ALTER TABLE command_idempotency RENAME COLUMN command_id TO idempotency_key;
ALTER TABLE command_idempotency ADD COLUMN scope_marker TEXT NOT NULL DEFAULT 'new-stream';
ALTER TABLE command_idempotency RENAME COLUMN result TO legacy_result;
ALTER TABLE command_idempotency ADD COLUMN result_bytes BYTEA;
ALTER TABLE command_idempotency ADD COLUMN sequence_numbers BIGINT[] NOT NULL DEFAULT '{}';
ALTER TABLE command_idempotency ADD COLUMN cursor_tokens TEXT[] NOT NULL DEFAULT '{}';

UPDATE command_idempotency
SET result_bytes = convert_to(legacy_result::text, 'UTF8'),
    cursor_tokens = ARRAY[COALESCE(legacy_result ->> 'cursor', '')];

ALTER TABLE command_idempotency ALTER COLUMN result_bytes SET NOT NULL;
ALTER TABLE command_idempotency DROP COLUMN legacy_result;
ALTER TABLE command_idempotency DROP CONSTRAINT command_idempotency_pkey;
ALTER TABLE command_idempotency
    ADD PRIMARY KEY (principal_id, command_type, scope_marker, idempotency_key);
