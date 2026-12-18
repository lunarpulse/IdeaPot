-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- The one blob store this ledger is bound to, mirroring PG 0023: an opaque
-- UUID written once by the operator's explicit bind (the first binding wins).
CREATE TABLE IF NOT EXISTS blob_store_binding (
 singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
 store_id TEXT NOT NULL
);
