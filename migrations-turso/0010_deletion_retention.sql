-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Operator statements about backup and provider copies of a deletion request,
-- mirroring PG 0021: opaque labels, times in UTC microseconds, never text.
CREATE TABLE IF NOT EXISTS deletion_retained_copy (
 request_event_id TEXT NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('backup', 'provider')),
 label TEXT NOT NULL CHECK(length(label) BETWEEN 1 AND 80),
 registered_at INTEGER NOT NULL,
 retain_until INTEGER,
 gone_at INTEGER,
 gone_evidence TEXT CHECK(gone_evidence IN ('retention_elapsed', 'removed_by_operator')),
 PRIMARY KEY (request_event_id, kind, label)
);

CREATE TABLE IF NOT EXISTS deletion_inventory_attestation (
 request_event_id TEXT NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('backup', 'provider')),
 attested_at INTEGER NOT NULL,
 PRIMARY KEY (request_event_id, kind)
);
