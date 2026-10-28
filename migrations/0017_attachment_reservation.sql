-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- AD-12 upload reservations. A reservation binds an uploaded blob key to its
-- principal and topic until `expires_at_micros`. A registration commit moves
-- it reserved -> committed (recording the material) inside the commit
-- transaction; cleanup moves an expired one reserved -> reclaiming before
-- deleting the blob and reclaiming -> reclaimed afterwards. The two
-- transitions are conditional updates on `state` and `expires_at_micros`, so
-- exactly one wins a row. Committed and reclaimed rows are kept for audit and
-- rerun decisions. Identifiers are canonical lowercase-hyphen TEXT (0014).
CREATE TABLE attachment_reservation (
    blob_key TEXT PRIMARY KEY,
    principal_id TEXT NOT NULL,
    topic_id TEXT NOT NULL,
    state TEXT NOT NULL
        CHECK (state IN ('reserved', 'committed', 'reclaiming', 'reclaimed')),
    reserved_at_micros BIGINT NOT NULL,
    expires_at_micros BIGINT NOT NULL CHECK (expires_at_micros > reserved_at_micros),
    material_id TEXT,
    CHECK ((state = 'committed') = (material_id IS NOT NULL))
);
-- Cleanup scans reserved rows by expiry and resumes reclaiming rows.
CREATE INDEX attachment_reservation_cleanup_idx
    ON attachment_reservation(state, expires_at_micros);
