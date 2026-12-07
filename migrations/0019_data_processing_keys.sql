-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Keyed data-processing approvals (AD-11, DF-3): one current approval per
-- (topic, provider, purpose). A projection of the approval and withdrawal
-- events; every change raises `version`. `revoked_by` is set while the key is
-- withdrawn, and the withdrawn settings stay as the record of what was revoked.
CREATE TABLE IF NOT EXISTS data_processing_key_approval (
    topic_id TEXT NOT NULL,
    provider TEXT NOT NULL,
    purpose TEXT NOT NULL,
    model_id TEXT NOT NULL,
    store_responses BOOLEAN NOT NULL,
    hosted_tools JSONB NOT NULL,
    approver_id TEXT NOT NULL,
    training_use_excluded BOOLEAN,
    abuse_log_retention_accepted BOOLEAN,
    abuse_log_note TEXT,
    subprocessors_reviewed_on TEXT,
    revoked_by TEXT,
    version BIGINT NOT NULL CHECK (version > 0),
    ledger_position BIGINT NOT NULL,
    PRIMARY KEY (topic_id, provider, purpose)
);

-- Cutover: only the LAST list-shaped approval (the one approval the earlier
-- code actually honoured) seeds the keys, each listed topic at version 1.
-- Earlier lists granted nothing and stay in the ledger as history. A database
-- without any approval stays empty.
INSERT INTO data_processing_key_approval
    (topic_id, provider, purpose, model_id, store_responses, hosted_tools,
     approver_id, version, ledger_position)
SELECT listed.topic_id, a.provider, a.purpose, a.model_id, a.store_responses,
       a.hosted_tools, a.approver_id, 1, a.ledger_position
FROM (
    SELECT provider, purpose, model_id, store_responses, hosted_tools,
           approver_id, approved_topic_ids, ledger_position
    FROM data_processing_approval
    ORDER BY ledger_position DESC
    LIMIT 1
) a
CROSS JOIN LATERAL unnest(a.approved_topic_ids) AS listed(topic_id)
ON CONFLICT (topic_id, provider, purpose) DO NOTHING;
