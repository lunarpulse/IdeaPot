-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
-- Erasure record of the content store (AD-4, AD-12). A deletion request removes
-- the stored bodies of an original and of the copies made from it; the row left
-- here names only the reference and the request that erased it, never text.
-- A read tells an erased body from a lost one by it, and a commit never writes
-- an erased reference again. Identifiers are canonical lowercase-hyphen TEXT (0014).
CREATE TABLE content_erasure (
    content_id TEXT NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0),
    cause_event_id TEXT NOT NULL,
    PRIMARY KEY (content_id, version)
);
