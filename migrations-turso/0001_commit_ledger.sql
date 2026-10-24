-- Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
CREATE TABLE IF NOT EXISTS events (
 sequence_number INTEGER PRIMARY KEY AUTOINCREMENT,
 stream_id TEXT NOT NULL, stream_version INTEGER NOT NULL CHECK(stream_version > 0),
 schema_version INTEGER NOT NULL, event_type TEXT NOT NULL, command_id TEXT NOT NULL,
 actor_kind TEXT NOT NULL, actor_id TEXT NOT NULL,
 payload BLOB NOT NULL, metadata TEXT NOT NULL,
 event_hash BLOB NOT NULL CHECK(length(event_hash) = 32),
 prev_hash BLOB NOT NULL CHECK(length(prev_hash) = 32),
 recorded_at INTEGER NOT NULL,
 UNIQUE(stream_id, stream_version)
);
CREATE TABLE IF NOT EXISTS topic_content (
 content_id TEXT NOT NULL, version INTEGER NOT NULL, body TEXT NOT NULL,
 PRIMARY KEY(content_id, version)
);
CREATE TABLE IF NOT EXISTS command_idempotency (
 principal_id TEXT NOT NULL, command_type TEXT NOT NULL, scope_marker TEXT NOT NULL,
 idempotency_key TEXT NOT NULL, request_digest BLOB NOT NULL CHECK(length(request_digest) = 32),
 result_bytes BLOB NOT NULL, sequence_numbers TEXT NOT NULL, cursor_tokens TEXT NOT NULL,
 PRIMARY KEY(principal_id, command_type, scope_marker, idempotency_key)
);
