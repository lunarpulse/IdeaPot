-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Dev-runtime tables mirrored from the PG backend (story 2.10): accounts and
-- sessions (0007), the topic·access·AI projection family (0007/0009/0010) and
-- the legacy ledger append idempotency record (0003). UUIDs are canonical
-- lowercase-hyphen TEXT and times are unix epoch microseconds INTEGER, per the
-- architecture's ID/time conventions.
CREATE TABLE IF NOT EXISTS accounts (
    account_id TEXT PRIMARY KEY,
    handle TEXT NOT NULL UNIQUE,
    password_salt BLOB NOT NULL,
    password_hash BLOB NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS auth_sessions (
    session_hash BLOB PRIMARY KEY CHECK (length(session_hash) = 32),
    account_id TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    revoked_at INTEGER,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_auth_sessions_account ON auth_sessions(account_id);

CREATE TABLE IF NOT EXISTS topic_list_projection (
    topic_id TEXT PRIMARY KEY,
    owner_id TEXT NOT NULL,
    title_content_id TEXT NOT NULL,
    title_version INTEGER NOT NULL,
    purpose_content_id TEXT NOT NULL,
    purpose_version INTEGER NOT NULL,
    ledger_position INTEGER NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS idx_topic_list_owner_position
    ON topic_list_projection(owner_id, ledger_position);

CREATE TABLE IF NOT EXISTS topic_member_projection (
    topic_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    ledger_position INTEGER NOT NULL,
    PRIMARY KEY (topic_id, member_id)
);
CREATE INDEX IF NOT EXISTS idx_topic_member_member_position
    ON topic_member_projection(member_id, ledger_position, topic_id);

CREATE TABLE IF NOT EXISTS topic_related_projection (
    topic_id TEXT NOT NULL,
    member_id TEXT NOT NULL,
    reason_content_id TEXT NOT NULL,
    reason_version INTEGER NOT NULL,
    ledger_position INTEGER NOT NULL,
    PRIMARY KEY (topic_id, member_id)
);

CREATE TABLE IF NOT EXISTS topic_access_version_projection (
    topic_id TEXT PRIMARY KEY,
    stream_version INTEGER NOT NULL,
    ledger_position INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS ai_session_projection (
    session_id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    title_content_id TEXT NOT NULL,
    title_version INTEGER NOT NULL,
    purpose_content_id TEXT NOT NULL,
    purpose_version INTEGER NOT NULL,
    question_limit INTEGER NOT NULL CHECK (question_limit > 0),
    questions_used INTEGER NOT NULL DEFAULT 0 CHECK (questions_used >= 0),
    exhausted INTEGER NOT NULL DEFAULT 0,
    resumed INTEGER NOT NULL DEFAULT 0,
    ledger_position INTEGER NOT NULL UNIQUE,
    UNIQUE (topic_id, owner_id)
);
CREATE INDEX IF NOT EXISTS idx_ai_session_owner ON ai_session_projection(owner_id);

CREATE TABLE IF NOT EXISTS data_processing_approval (
    approval_id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    model_id TEXT NOT NULL,
    purpose TEXT NOT NULL,
    store_responses INTEGER NOT NULL,
    hosted_tools TEXT NOT NULL,
    approver_id TEXT NOT NULL,
    approved_topic_ids TEXT NOT NULL,
    ledger_position INTEGER NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS idx_data_processing_position
    ON data_processing_approval(ledger_position DESC);

CREATE TABLE IF NOT EXISTS processed_commands (
    stream_id TEXT NOT NULL,
    command_id TEXT NOT NULL,
    sequence_number INTEGER NOT NULL,
    PRIMARY KEY (stream_id, command_id)
);
