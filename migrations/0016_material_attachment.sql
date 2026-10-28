-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Binary-original metadata for materials registered with an attachment (PDF
-- tracer). Written in the same commit transaction as the MaterialRegistered
-- event; the bytes live in the BlobStorePort. Identifiers are canonical
-- lowercase-hyphen TEXT (0014); `digest` is the lowercase hex SHA-256.
CREATE TABLE material_attachment (
    material_id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL,
    blob_key TEXT NOT NULL,
    digest TEXT NOT NULL CHECK (digest ~ '^[0-9a-f]{64}$'),
    size_bytes BIGINT NOT NULL CHECK (size_bytes >= 0),
    media_type TEXT NOT NULL,
    channel TEXT NOT NULL,
    extraction TEXT NOT NULL
);
CREATE INDEX material_attachment_topic_idx ON material_attachment(topic_id);
