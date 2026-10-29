-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Story 3.5: an original per material version, mirroring PG 0018. SQLite
-- cannot change a primary key in place, so the table is rebuilt keyed by
-- (material_id, version) and every existing row becomes the registration,
-- version 1. `migrate` applies this once, inside one IMMEDIATE transaction,
-- only while `material_attachment` still lacks the `version` column.
CREATE TABLE material_attachment_versioned (
 material_id TEXT NOT NULL,
 version INTEGER NOT NULL CHECK(version >= 1),
 topic_id TEXT NOT NULL,
 blob_key TEXT NOT NULL,
 digest TEXT NOT NULL CHECK(length(digest) = 64),
 size_bytes INTEGER NOT NULL CHECK(size_bytes >= 0),
 media_type TEXT NOT NULL,
 channel TEXT NOT NULL,
 extraction TEXT NOT NULL,
 extraction_issue TEXT CHECK(extraction_issue IS NULL OR extraction = 'Unconfirmed'),
 PRIMARY KEY (material_id, version)
);
INSERT INTO material_attachment_versioned(material_id,version,topic_id,blob_key,digest,size_bytes,media_type,channel,extraction)
 SELECT material_id,1,topic_id,blob_key,digest,size_bytes,media_type,channel,extraction FROM material_attachment;
DROP TABLE material_attachment;
ALTER TABLE material_attachment_versioned RENAME TO material_attachment;
CREATE INDEX material_attachment_topic_idx ON material_attachment(topic_id);
