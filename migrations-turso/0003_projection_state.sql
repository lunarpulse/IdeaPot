-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Generic keyed projection snapshots, published with generation/checkpoint CAS.
-- Mirrors the PG 0011 schema (story 2.8): the same unified version store the
-- reserved 'topic_projection' name rides (PG story 2.7).
CREATE TABLE IF NOT EXISTS projection_state_versions (
    projection_name TEXT NOT NULL PRIMARY KEY,
    generation INTEGER NOT NULL DEFAULT 0 CHECK (generation >= 0),
    checkpoint INTEGER NOT NULL DEFAULT 0 CHECK (checkpoint >= 0)
);

CREATE TABLE IF NOT EXISTS projection_state_entries (
    projection_name TEXT NOT NULL REFERENCES projection_state_versions(projection_name),
    state_key TEXT NOT NULL,
    state BLOB NOT NULL,
    PRIMARY KEY (projection_name, state_key)
);
