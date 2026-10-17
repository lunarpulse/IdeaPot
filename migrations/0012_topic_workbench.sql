-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Metadata-only index from material and claim streams to their topic; records are
-- reconstructed from the ledger. No backfill: these stream types start with 0012.
CREATE TABLE topic_workbench_stream_projection (
    stream_id UUID PRIMARY KEY,
    topic_id UUID NOT NULL,
    ledger_position BIGINT NOT NULL CHECK (ledger_position > 0)
);
CREATE INDEX topic_workbench_stream_topic_idx ON topic_workbench_stream_projection(topic_id);
