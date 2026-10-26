-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Stream → workbench topic attribution, mirroring the PG table of the same
-- rule (first attribution wins; ledger_position is the latest attributed
-- event position). Written inside commit transactions; read by the AD-2
-- topic-scoped commit guard.
CREATE TABLE IF NOT EXISTS topic_workbench_stream_projection (
 stream_id TEXT NOT NULL PRIMARY KEY,
 topic_id TEXT NOT NULL,
 ledger_position INTEGER NOT NULL
);
