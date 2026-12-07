-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Keyed data-processing approvals (AD-11, DF-3), mirroring PG 0019: one
-- current approval per (topic, provider, purpose), a projection of the
-- approval and withdrawal events. Every change raises `version`; `revoked_by`
-- is set while the key is withdrawn. The cutover from the earlier list-shaped
-- approval (the LAST list seeds each listed topic at version 1) runs in
-- `migrate` once the table exists, because it unpacks a JSON list.
CREATE TABLE IF NOT EXISTS data_processing_key_approval (
 topic_id TEXT NOT NULL,
 provider TEXT NOT NULL,
 purpose TEXT NOT NULL,
 model_id TEXT NOT NULL,
 store_responses INTEGER NOT NULL,
 hosted_tools TEXT NOT NULL,
 approver_id TEXT NOT NULL,
 training_use_excluded INTEGER,
 abuse_log_retention_accepted INTEGER,
 abuse_log_note TEXT,
 subprocessors_reviewed_on TEXT,
 revoked_by TEXT,
 version INTEGER NOT NULL CHECK(version >= 1),
 ledger_position INTEGER NOT NULL,
 PRIMARY KEY (topic_id, provider, purpose)
);
