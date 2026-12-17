-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- What an operator states about the copies a deletion request cannot remove at
-- once (8.8): backup sets and provider-held copies. The product cannot open
-- either, so these rows are statements, never findings: which copies exist for
-- one request (kind and an opaque label, never a body, title or digest), how
-- long each is known to be retained, when it was confirmed gone, and that the
-- list of one kind is complete. Completion is derived from them on each read
-- and is never stored. Identifiers are canonical lowercase-hyphen TEXT (0014);
-- times are UTC microseconds.
CREATE TABLE deletion_retained_copy (
    request_event_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('backup', 'provider')),
    label TEXT NOT NULL CHECK (label ~ '^[A-Za-z0-9._:-]{1,80}$'),
    registered_at BIGINT NOT NULL,
    retain_until BIGINT,
    gone_at BIGINT,
    gone_evidence TEXT CHECK (gone_evidence IN ('retention_elapsed', 'removed_by_operator')),
    CHECK ((gone_at IS NULL) = (gone_evidence IS NULL)),
    PRIMARY KEY (request_event_id, kind, label)
);

CREATE TABLE deletion_inventory_attestation (
    request_event_id TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('backup', 'provider')),
    attested_at BIGINT NOT NULL,
    PRIMARY KEY (request_event_id, kind)
);
