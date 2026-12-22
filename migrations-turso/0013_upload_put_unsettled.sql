-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- A revision upload whose put has begun and whose outcome its writer never
-- learned (8.40), mirroring PG 0024.
CREATE TABLE IF NOT EXISTS attachment_put_unsettled (
 blob_key TEXT NOT NULL PRIMARY KEY REFERENCES attachment_reservation(blob_key)
);
