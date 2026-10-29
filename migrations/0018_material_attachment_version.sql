-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Story 3.5: an original per material version. A non-Markdown revision
-- records its new original next to the earlier ones, so the key becomes
-- (material_id, version); every existing row is the registration, version 1.
-- `extraction_issue` names why extraction stayed unconfirmed (NULL when
-- extracted and for originals recorded before extraction existed).
ALTER TABLE material_attachment
    ADD COLUMN version BIGINT NOT NULL DEFAULT 1 CHECK (version >= 1),
    ADD COLUMN extraction_issue TEXT
        CHECK (extraction_issue IS NULL OR extraction = 'Unconfirmed');
ALTER TABLE material_attachment ALTER COLUMN version DROP DEFAULT;
ALTER TABLE material_attachment DROP CONSTRAINT material_attachment_pkey;
ALTER TABLE material_attachment ADD PRIMARY KEY (material_id, version);
