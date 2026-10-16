-- Current topic membership and participation relevance projections.
CREATE TABLE IF NOT EXISTS topic_member_projection (
    topic_id UUID NOT NULL REFERENCES topic_list_projection(topic_id),
    member_id UUID NOT NULL REFERENCES accounts(account_id),
    ledger_position BIGINT NOT NULL,
    PRIMARY KEY (topic_id, member_id)
);
CREATE INDEX IF NOT EXISTS idx_topic_member_member_position
    ON topic_member_projection(member_id, ledger_position, topic_id);

CREATE TABLE IF NOT EXISTS topic_related_projection (
    topic_id UUID NOT NULL REFERENCES topic_list_projection(topic_id),
    member_id UUID NOT NULL REFERENCES accounts(account_id),
    reason_content_id UUID NOT NULL,
    reason_version BIGINT NOT NULL,
    ledger_position BIGINT NOT NULL,
    PRIMARY KEY (topic_id, member_id)
);

CREATE TABLE IF NOT EXISTS topic_access_version_projection (
    topic_id UUID PRIMARY KEY REFERENCES topic_list_projection(topic_id),
    stream_version BIGINT NOT NULL,
    ledger_position BIGINT NOT NULL
);

-- Existing topics retain their prior owner-only visibility.
INSERT INTO topic_member_projection (topic_id, member_id, ledger_position)
SELECT topic_id, owner_id, ledger_position
FROM topic_list_projection
ON CONFLICT (topic_id, member_id) DO NOTHING;

INSERT INTO topic_access_version_projection (topic_id, stream_version, ledger_position)
SELECT e.stream_id, MAX(e.stream_version), MAX(e.sequence_number)
FROM events e
JOIN topic_list_projection t ON t.topic_id = e.stream_id
WHERE e.event_type = 'TopicOpened'
GROUP BY e.stream_id
ON CONFLICT (topic_id) DO NOTHING;
