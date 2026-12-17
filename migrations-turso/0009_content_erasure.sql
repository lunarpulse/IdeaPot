-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Erasure record of the content store, mirroring PG 0020: the reference of a
-- removed body and the request that erased it, never text.
CREATE TABLE IF NOT EXISTS content_erasure (
 content_id TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version > 0),
 cause_event_id TEXT NOT NULL,
 PRIMARY KEY (content_id, version)
);
