-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- The one blob store this ledger is bound to (8.30). The value is an opaque
-- UUID that the store keeps in its own marker (`.ideapot-store-id`); no path,
-- URL, bucket or prefix is the identity. An absence read from a blob store
-- counts as removal evidence only when the store's marker equals this id. The
-- row is written once, by the operator's explicit bind, and never replaced:
-- the first binding wins. Canonical lowercase-hyphen TEXT (0014).
CREATE TABLE blob_store_binding (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    store_id TEXT NOT NULL
);
