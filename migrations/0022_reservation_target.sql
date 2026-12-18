-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- The material a revision upload is for (8.17). An upload that names its
-- material records it here; the commit of that material's deletion request
-- moves the still-reserved rows to reclaiming in its own transaction, so a
-- later revision commit is refused, and the removal list names every
-- non-committed reservation of the material. NULL for registration uploads and
-- uploads that name none: a target is never inferred from the principal or the
-- topic. Identifiers are canonical lowercase-hyphen TEXT (0014).
ALTER TABLE attachment_reservation ADD COLUMN target_material_id TEXT;
CREATE INDEX attachment_reservation_target_idx
    ON attachment_reservation(target_material_id)
    WHERE target_material_id IS NOT NULL;
