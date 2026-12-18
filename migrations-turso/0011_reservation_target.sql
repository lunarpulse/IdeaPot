-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- The material a revision upload is for (8.17), mirroring PG 0022. NULL for
-- registration uploads and uploads that name none. Applied once: the column
-- add is not re-runnable, so `reservation_target` runs this file only while
-- the table lacks the column.
ALTER TABLE attachment_reservation ADD COLUMN target_material_id TEXT;
CREATE INDEX IF NOT EXISTS attachment_reservation_target_idx
 ON attachment_reservation(target_material_id);
