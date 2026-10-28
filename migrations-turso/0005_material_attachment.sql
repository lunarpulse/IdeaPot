-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Binary-original metadata for materials registered with an attachment,
-- mirroring PG 0016. Written inside commit transactions; the bytes live in
-- the BlobStorePort. `digest` is the lowercase hex SHA-256.
CREATE TABLE IF NOT EXISTS material_attachment (
 material_id TEXT NOT NULL PRIMARY KEY,
 topic_id TEXT NOT NULL,
 blob_key TEXT NOT NULL,
 digest TEXT NOT NULL CHECK(length(digest) = 64),
 size_bytes INTEGER NOT NULL CHECK(size_bytes >= 0),
 media_type TEXT NOT NULL,
 channel TEXT NOT NULL,
 extraction TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS material_attachment_topic_idx ON material_attachment(topic_id);
