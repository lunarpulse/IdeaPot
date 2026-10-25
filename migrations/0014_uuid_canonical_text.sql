-- Story 2.3: store UUID-valued columns as canonical lowercase-hyphen TEXT.
--
-- Rationale (AD-2/AD-12 ID 규약): every identifier crossing the storage
-- boundary uses the canonical lowercase-hyphen UUID text form so PG and Turso
-- (TEXT-only) share one representation and stored bytes are directly
-- comparable across backends.
--
-- Scope: UUID-typed columns (and the single UUID[] column) only. BYTEA
-- columns (payload/event_hash/prev_hash/session_hash/request_digest/state)
-- are hash/payload bytes, not identifiers, and are intentionally unchanged.
-- `uuid::text` always emits the canonical lowercase-hyphen form; `lower(...)`
-- is belt-and-braces documentation of the invariant.
--
-- Pattern (per 0013): one atomic migration inside the migration advisory
-- lock; fail-fast; constraints preserved. Foreign keys are dropped first
-- (PG refuses ALTER TYPE on FK columns) and re-added after conversion.
-- sqlx runs this file in a single transaction; reruns are prevented by the
-- migrations bookkeeping table.

-- 1. Drop FK constraints that pin uuid columns.
ALTER TABLE auth_sessions                    DROP CONSTRAINT IF EXISTS auth_sessions_account_id_fkey;
ALTER TABLE topic_list_projection            DROP CONSTRAINT IF EXISTS topic_list_projection_owner_id_fkey;
ALTER TABLE ai_session_projection            DROP CONSTRAINT IF EXISTS ai_session_projection_owner_id_fkey;
ALTER TABLE data_processing_approval         DROP CONSTRAINT IF EXISTS data_processing_approval_approver_id_fkey;
ALTER TABLE topic_member_projection          DROP CONSTRAINT IF EXISTS topic_member_projection_topic_id_fkey;
ALTER TABLE topic_member_projection          DROP CONSTRAINT IF EXISTS topic_member_projection_member_id_fkey;
ALTER TABLE topic_related_projection         DROP CONSTRAINT IF EXISTS topic_related_projection_topic_id_fkey;
ALTER TABLE topic_related_projection         DROP CONSTRAINT IF EXISTS topic_related_projection_member_id_fkey;
ALTER TABLE topic_access_version_projection  DROP CONSTRAINT IF EXISTS topic_access_version_projection_topic_id_fkey;

-- 2. Convert uuid columns to canonical TEXT.
ALTER TABLE events                            ALTER COLUMN stream_id  TYPE TEXT USING lower(stream_id::text),
                                              ALTER COLUMN command_id TYPE TEXT USING lower(command_id::text);
ALTER TABLE processed_commands                ALTER COLUMN stream_id  TYPE TEXT USING lower(stream_id::text),
                                              ALTER COLUMN command_id TYPE TEXT USING lower(command_id::text);
ALTER TABLE command_idempotency               ALTER COLUMN principal_id TYPE TEXT USING lower(principal_id::text),
                                              ALTER COLUMN idempotency_key TYPE TEXT USING lower(idempotency_key::text);
ALTER TABLE comment_thread_summaries          ALTER COLUMN stream_id  TYPE TEXT USING lower(stream_id::text);
ALTER TABLE accounts                          ALTER COLUMN account_id TYPE TEXT USING lower(account_id::text);
ALTER TABLE auth_sessions                     ALTER COLUMN account_id TYPE TEXT USING lower(account_id::text);
ALTER TABLE topic_content                     ALTER COLUMN content_id TYPE TEXT USING lower(content_id::text);
ALTER TABLE topic_list_projection             ALTER COLUMN topic_id          TYPE TEXT USING lower(topic_id::text),
                                              ALTER COLUMN owner_id          TYPE TEXT USING lower(owner_id::text),
                                              ALTER COLUMN title_content_id  TYPE TEXT USING lower(title_content_id::text),
                                              ALTER COLUMN purpose_content_id TYPE TEXT USING lower(purpose_content_id::text);
ALTER TABLE ai_session_projection             ALTER COLUMN session_id         TYPE TEXT USING lower(session_id::text),
                                              ALTER COLUMN topic_id          TYPE TEXT USING lower(topic_id::text),
                                              ALTER COLUMN owner_id          TYPE TEXT USING lower(owner_id::text),
                                              ALTER COLUMN title_content_id  TYPE TEXT USING lower(title_content_id::text),
                                              ALTER COLUMN purpose_content_id TYPE TEXT USING lower(purpose_content_id::text);
ALTER TABLE data_processing_approval          ALTER COLUMN approval_id       TYPE TEXT USING lower(approval_id::text),
                                              ALTER COLUMN approver_id       TYPE TEXT USING lower(approver_id::text),
                                              -- uuid[]::text[] casts elementwise to the canonical
                                              -- lowercase-hyphen form; empty arrays stay empty.
                                              ALTER COLUMN approved_topic_ids TYPE TEXT[] USING approved_topic_ids::text[];
ALTER TABLE topic_member_projection           ALTER COLUMN topic_id  TYPE TEXT USING lower(topic_id::text),
                                              ALTER COLUMN member_id TYPE TEXT USING lower(member_id::text);
ALTER TABLE topic_related_projection          ALTER COLUMN topic_id          TYPE TEXT USING lower(topic_id::text),
                                              ALTER COLUMN member_id         TYPE TEXT USING lower(member_id::text),
                                              ALTER COLUMN reason_content_id TYPE TEXT USING lower(reason_content_id::text);
ALTER TABLE topic_access_version_projection   ALTER COLUMN topic_id  TYPE TEXT USING lower(topic_id::text);
ALTER TABLE topic_workbench_stream_projection ALTER COLUMN stream_id TYPE TEXT USING lower(stream_id::text),
                                              ALTER COLUMN topic_id  TYPE TEXT USING lower(topic_id::text);

-- 3. Re-install the dropped FK constraints (unchanged semantics).
ALTER TABLE auth_sessions
    ADD CONSTRAINT auth_sessions_account_id_fkey
    FOREIGN KEY (account_id) REFERENCES accounts(account_id);
ALTER TABLE topic_list_projection
    ADD CONSTRAINT topic_list_projection_owner_id_fkey
    FOREIGN KEY (owner_id) REFERENCES accounts(account_id);
ALTER TABLE ai_session_projection
    ADD CONSTRAINT ai_session_projection_owner_id_fkey
    FOREIGN KEY (owner_id) REFERENCES accounts(account_id);
ALTER TABLE data_processing_approval
    ADD CONSTRAINT data_processing_approval_approver_id_fkey
    FOREIGN KEY (approver_id) REFERENCES accounts(account_id);
ALTER TABLE topic_member_projection
    ADD CONSTRAINT topic_member_projection_topic_id_fkey
    FOREIGN KEY (topic_id) REFERENCES topic_list_projection(topic_id),
    ADD CONSTRAINT topic_member_projection_member_id_fkey
    FOREIGN KEY (member_id) REFERENCES accounts(account_id);
ALTER TABLE topic_related_projection
    ADD CONSTRAINT topic_related_projection_topic_id_fkey
    FOREIGN KEY (topic_id) REFERENCES topic_list_projection(topic_id),
    ADD CONSTRAINT topic_related_projection_member_id_fkey
    FOREIGN KEY (member_id) REFERENCES accounts(account_id);
ALTER TABLE topic_access_version_projection
    ADD CONSTRAINT topic_access_version_projection_topic_id_fkey
    FOREIGN KEY (topic_id) REFERENCES topic_list_projection(topic_id);
