-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- A revision upload whose put has begun and whose outcome its writer never
-- learned (8.40), mirroring PG 0024.
CREATE TABLE IF NOT EXISTS attachment_put_unsettled (
 blob_key TEXT NOT NULL PRIMARY KEY REFERENCES attachment_reservation(blob_key)
);
-- Applied once (`upload_put_unsettled` runs this file only while the table is
-- missing): a writer of an earlier version recorded nothing, so every
-- uncommitted revision upload that exists at the upgrade is treated as
-- unsettled, mirroring PG 0024.
INSERT OR IGNORE INTO attachment_put_unsettled(blob_key)
SELECT blob_key FROM attachment_reservation
WHERE target_material_id IS NOT NULL AND state <> 'committed';
