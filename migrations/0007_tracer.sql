-- Tracer accounts, sessions, versioned topic content, idempotency and S-01 read model.
CREATE TABLE IF NOT EXISTS accounts (
    account_id UUID PRIMARY KEY,
    handle TEXT NOT NULL UNIQUE,
    password_salt BYTEA NOT NULL,
    password_hash BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS auth_sessions (
    session_hash BYTEA PRIMARY KEY CHECK (length(session_hash) = 32),
    account_id UUID NOT NULL REFERENCES accounts(account_id),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_auth_sessions_account ON auth_sessions(account_id);

CREATE TABLE IF NOT EXISTS topic_content (
    content_id UUID NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0),
    body TEXT NOT NULL,
    PRIMARY KEY (content_id, version)
);

CREATE TABLE IF NOT EXISTS command_idempotency (
    principal_id UUID NOT NULL,
    command_type TEXT NOT NULL,
    command_id UUID NOT NULL,
    request_digest BYTEA NOT NULL CHECK (length(request_digest) = 32),
    result JSONB NOT NULL,
    PRIMARY KEY (principal_id, command_type, command_id)
);

CREATE TABLE IF NOT EXISTS topic_list_projection (
    topic_id UUID PRIMARY KEY,
    owner_id UUID NOT NULL REFERENCES accounts(account_id),
    title_content_id UUID NOT NULL,
    title_version BIGINT NOT NULL,
    purpose_content_id UUID NOT NULL,
    purpose_version BIGINT NOT NULL,
    ledger_position BIGINT NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS idx_topic_list_owner_position
    ON topic_list_projection(owner_id, ledger_position);

CREATE TABLE IF NOT EXISTS topic_projection_checkpoint (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    ledger_position BIGINT NOT NULL
);
INSERT INTO topic_projection_checkpoint(singleton, ledger_position)
VALUES (TRUE, 0) ON CONFLICT (singleton) DO NOTHING;
