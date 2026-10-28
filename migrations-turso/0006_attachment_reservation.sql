-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- AD-12 upload reservations, mirroring PG 0017. The commit transition
-- (reserved -> committed) and the cleanup claim (reserved -> reclaiming) are
-- conditional updates inside IMMEDIATE transactions, so exactly one wins a
-- row. Committed and reclaimed rows are kept for audit and rerun decisions.
CREATE TABLE IF NOT EXISTS attachment_reservation (
 blob_key TEXT NOT NULL PRIMARY KEY,
 principal_id TEXT NOT NULL,
 topic_id TEXT NOT NULL,
 state TEXT NOT NULL CHECK(state IN ('reserved','committed','reclaiming','reclaimed')),
 reserved_at_micros INTEGER NOT NULL,
 expires_at_micros INTEGER NOT NULL CHECK(expires_at_micros > reserved_at_micros),
 material_id TEXT,
 CHECK((state = 'committed') = (material_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS attachment_reservation_cleanup_idx ON attachment_reservation(state, expires_at_micros);
