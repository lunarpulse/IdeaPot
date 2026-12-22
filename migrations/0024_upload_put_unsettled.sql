-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- A revision upload whose put has begun and whose outcome its writer never
-- learned (8.40). The writer records the key before it sends the put and
-- removes the row when the put returned; a row that stays is a writer that
-- died (or lost the answer) with the put possibly in flight. The store can
-- still apply such a put after the key was deleted, and nothing in the
-- product can see it, so the removal of the upload's material is never
-- confirmed while the row exists. The row is kept even after the reservation
-- is reclaimed: absence of the object proves nothing about a late put.
-- Canonical lowercase-hyphen TEXT (0014).
CREATE TABLE attachment_put_unsettled (
    blob_key TEXT PRIMARY KEY REFERENCES attachment_reservation(blob_key)
);
-- A writer of an earlier version recorded nothing: every uncommitted revision
-- upload that exists at the upgrade may have a put in flight, so each is
-- treated as unsettled (conservative; new writers settle their own).
INSERT INTO attachment_put_unsettled (blob_key)
SELECT blob_key FROM attachment_reservation
WHERE target_material_id IS NOT NULL AND state <> 'committed';
