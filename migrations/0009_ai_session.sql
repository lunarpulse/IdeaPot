-- Private AI sessions and provider processing approval.
CREATE TABLE IF NOT EXISTS ai_session_projection (
    session_id UUID PRIMARY KEY,
    topic_id UUID NOT NULL,
    owner_id UUID NOT NULL REFERENCES accounts(account_id),
    title_content_id UUID NOT NULL,
    title_version BIGINT NOT NULL,
    purpose_content_id UUID NOT NULL,
    purpose_version BIGINT NOT NULL,
    question_limit INTEGER NOT NULL CHECK (question_limit > 0),
    questions_used INTEGER NOT NULL DEFAULT 0 CHECK (questions_used >= 0),
    exhausted BOOLEAN NOT NULL DEFAULT FALSE,
    resumed BOOLEAN NOT NULL DEFAULT FALSE,
    ledger_position BIGINT NOT NULL UNIQUE,
    UNIQUE (topic_id, owner_id)
);
CREATE INDEX IF NOT EXISTS idx_ai_session_owner ON ai_session_projection(owner_id);

CREATE TABLE IF NOT EXISTS data_processing_approval (
    approval_id UUID PRIMARY KEY,
    provider TEXT NOT NULL,
    model_id TEXT NOT NULL,
    purpose TEXT NOT NULL,
    store_responses BOOLEAN NOT NULL,
    hosted_tools JSONB NOT NULL,
    approver_id UUID NOT NULL REFERENCES accounts(account_id),
    approved_topic_ids UUID[] NOT NULL,
    ledger_position BIGINT NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS idx_data_processing_position ON data_processing_approval(ledger_position DESC);
