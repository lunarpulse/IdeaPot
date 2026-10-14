# U54 architecture spine — adversarial review

## Verdict

Incorrect for independent implementation handoff: the update leaves five high-severity and seven medium-severity integration holes in SSE delivery, attachment lifecycle, and shared execution contracts.

**Counts:** critical 0 · high 5 · medium 7 · low 0.

## Scope and evidence

Reviewed the complete updated spine, update entries 76–89 in its memlog, decisions D52–D58, the consuming SPEC, CONVENTIONS.md, and the relevant EXPERIENCE authorization/stale-state contracts. The earlier adversarial review was read to avoid re-reporting its already-addressed pre-update issues. Existing application code was not treated as a compatibility constraint (D32).

The supplied update description and memlog identify the changed decisions. Both the scoped `git diff` and scoped `git log -3` returned no output; therefore no claim is made that a Git baseline independently established the update. Locations below refer to the current spine and to the update boundaries supplied for this assignment.

Pairs below are **constructed counterexamples**, not observed runtime failures. Each describes independently permitted choices at an undefined boundary; combining those choices demonstrates why the initiative-level contract does not yet ensure interoperability. No builds, tests, lint, formatter, or runtime checks were run. Only this review file was written.

## Findings

### ADV-U54-01 — Deliver notifications for every composition root

- **Severity:** high
- **Location:** AD-15 Rule, line 149; container convention, line 168; Structural Seed composition roots.
- **Problem / compliant pair:** Unit A implements CLI commands through application, decide and CommitPort, publishing a notification in its own process after success. Unit B implements the server SSE hub using only its own in-process post-commit publications. This satisfies the publication mechanism in AD-15 and the separate commands required by D58. However, a browser connected to server never sees a CLI commit. The same boundary applies to any AD-2 command executed by daemon. Ledger replay on reconnection does not repair a connection that remains open indefinitely.
- **Impact:** Current views and change-impact indicators do not refresh for writes outside server, although the writes are successfully committed.
- **Concrete tightened AD text:** “The server SSE delivery loop reads all committed events from the global ledger, regardless of whether server, daemon, or cli committed them. Local post-commit publication is only a wake-up optimization. The authoritative delivery cursor is advanced by LedgerReaderPort reads; loss of a local wake-up cannot lose a committed change. DB-specific notifications are not required.”

### ADV-U54-02 — Close the replay/live seam and preserve cursor order

- **Severity:** high
- **Location:** AD-15 Rule, line 149; AD-12 global ledger ordering.
- **Problem / compliant pair:** Unit A implements reconnection by replaying after Last-Event-ID through current position P. Unit B installs the live subscription after that replay. A commit between those actions is neither replayed nor observed live. A second permitted split assigns positions in CommitPort but publishes from the independently resumed handlers: P+1 can be emitted before P, making a reconnect cursor skip P if the connection breaks between deliveries. Ledger order itself is correct in both implementations; the transport handoff is not specified.
- **Impact:** Authorized changes can disappear from reconnection delivery even in a single server process.
- **Concrete tightened AD text:** “Each connection has one monotonically increasing ledger cursor. Replay and live delivery share an ordered ledger-reading loop. If a live queue is used, install it before capturing replay watermark H, replay through H, then drain only buffered positions greater than H in order; deduplicate overlap. Advance an emitted cursor only after delivering the corresponding authorized frame. On overflow or a handoff failure, reconnect and replay rather than silently skipping positions.”

### ADV-U54-03 — Invalidate rendered state after access loss without identifying records

- **Severity:** high
- **Location:** AD-15 Rule, line 149; AD-8; EXPERIENCE State Patterns / Access denied.
- **Problem / compliant pair:** Unit A correctly applies the new “can see the changed record” predicate and suppresses record notifications after a recipient loses sharing permission. Unit B correctly treats SSE as a requery trigger and waits for a notification before making its next ordinary authorized query. Neither invents a new authorization policy, but the revocation removes the very signal the view relies on. The old protected title/body can remain in the DOM, accessibility tree, and tab title while the connection stays open. EXPERIENCE explicitly requires removing this stale information on access loss; ordinary content-free record notifications cannot solve that case under the new filter.
- **Impact:** The new push design does not provide a compatible mechanism for the existing permission-loss UI contract.
- **Concrete tightened AD text:** “Ordinary record notifications retain the current AD-8 visibility check. Separately, affected authenticated sessions receive a content-free authorization-invalidation control signal that contains no record or topic identifier or change kind capable of revealing denied activity. On this signal, web clears protected rendered state and reauthorizes through normal queries before restoring it. Reconnection performs the same purge and authorization refresh before restoring views.”

### ADV-U54-04 — Carry the notification position into query freshness

- **Severity:** high
- **Location:** AD-15 Rule, line 149; UI e2e convention, line 167; AD-5 checkpoints.
- **Problem / compliant pair:** Unit A emits ledger position P immediately after commit. Unit B exposes a correctly checkpointed asynchronous projection currently at P-1. Web follows the new instruction to issue an ordinary query and receives the old projection; it has no notification when the projection subsequently reaches P. Both teams obey their local commit, projection, and query rules. Waiting for an SSE frame at P in e2e proves receipt of an invalidation, not that the queried view has applied it.
- **Impact:** A committed change can still appear unchanged after the mandated requery, and the new readiness convention allows flaky assertions or permanently stale views.
- **Concrete tightened AD text:** “Queries triggered by a change frame carry min_ledger_position=P. The response reports the checkpoint of the affected read model and does not report a current result below P. A read model that has not reached P returns an explicit pending/stale result and web retries until the barrier is met or presents a real failure. UI e2e waits for the applied query/view checkpoint, not merely SSE receipt.”

### ADV-U54-05 — Specify the shared SSE DTO and consumer dispatch

- **Severity:** medium
- **Location:** AD-15 Rule, line 149; wire ownership in Design Paradigm.
- **Problem / compliant pair:** Unit A sends named SSE events such as SourceAmended with snake_case topic_id and a module event name as change kind. Unit B registers a default EventSource message handler, or a named source handler, and expects camelCase topicId plus a coarse category enum. Both send/consume SSE carrying the required position, topic and kind. Browser dispatch nevertheless never invokes the expected handler, or deserialization rejects the payload. The generic wire naming convention does not define this new boundary.
- **Impact:** Notifications can be silently ignored or cannot be decoded even though both teams selected SSE and respected AD-8.
- **Concrete tightened AD text:** “wire owns one versioned ChangeNotificationWire schema and one ChangeKind enum shared by server and web. Fix the endpoint, SSE event name, field names and serialization; encode id as the decimal global ledger position and ensure its value agrees with the payload position. Every defined change kind has an explicit client invalidation branch. Unsupported frame versions/kinds trigger a safe authorization-and-view resynchronization rather than silent discard. Add shared producer/consumer frame fixtures.”

### ADV-U54-06 — Serialize GC against pending final commits

- **Severity:** high
- **Location:** AD-12 Rule, line 131; AD-2 upload-before-commit exception; daemon GC in Structural Seed.
- **Problem / compliant pair:** Unit A uploads under a unique UUIDv7 key, checks digest, and waits before attempting the DB commit. Unit B deletes currently unreferenced blobs once their configured grace period expires. A stalled upload-to-commit workflow can outlast that grace period: daemon deletes the blob, then the still-valid expected-version batch commits its reference. Both follow the stated ordering and grace rule. Rechecking existence alone would still leave a check/delete/commit race.
- **Impact:** A successful attachment commit can refer to missing bytes; the user is told the operation completed although the attachment cannot be read.
- **Concrete tightened AD text:** “application owns durable upload lifecycle metadata and its single transition protocol. Before exposing an upload to orphan collection, record a reservation/lease through the command path. The final content+ledger commit atomically changes a valid reservation to committed; GC atomically claims an expired uncommitted reservation as deleting. These transitions are mutually exclusive in the ledger/content backend. A final commit for an expired or GC-claimed reservation fails and requires a new upload key. GC never deletes a committed or live-reserved key. Include the final-commit/GC race and crash recovery in lifecycle conformance fixtures.”

### ADV-U54-07 — Define one blob reference and digest representation

- **Severity:** medium
- **Location:** AD-12 Rule, line 131; new BlobStorePort and ContentStore attachment metadata.
- **Problem / compliant pair:** Unit A represents digest as BLAKE3 hex over uploaded bytes. Unit B verifies SHA-256, treats digest as raw bytes, or substitutes the object store ETag. Each implements digest verification, mismatch rejection, and UUIDv7 keys as written. Those choices do not form one interoperable metadata/read contract. The new suite lists behavior but supplies no normative digest representation to its implementers or to attachment command authors.
- **Impact:** Correctly uploaded files fail cross-boundary verification, or a transport-specific ETag becomes the product integrity identifier.
- **Concrete tightened AD text:** “kernel owns BlobKey and ContentDigest primitives; application owns a shared BlobRef containing key, digest, and byte size. ContentDigest uses one named algorithm and encoding over the exact stored bytes (for example SHA-256 represented as 32 bytes internally and lowercase 64-character hex in serialized metadata). It is not an S3 ETag. All upload, commit, read, and deletion consumers use this reference contract. Blob conformance fixes identical byte/digest vectors and mismatch fixtures for memory, local-file, and S3 adapters.”

### ADV-U54-08 — Define attachment idempotency before key allocation

- **Severity:** medium
- **Location:** AD-2 Rule, line 71; AD-12 upload-per-attempt UUIDv7 key.
- **Problem / compliant pair:** Unit A normalizes an attachment upload into a command containing the newly allocated blob key. Unit B calculates its canonical request digest from that command before calling CommitPort. AD-2 fixes key scope and digest equality but does not say which side of upload normalization defines the attachment request. Retrying the same logical file input allocates a new key as AD-12 requires; the normalized digest changes, so the command team returns Conflict instead of the original result. Another team hashing the original logical file request returns success for the same user retry.
- **Impact:** Attachment retries behave differently from ordinary command retries and can reject a successfully committed request after response loss.
- **Concrete tightened AD text:** “For attachment commands, the canonical idempotency digest covers the authenticated logical request, target, declared expected versions, and file digest/size before storage-key allocation. Generated blob keys, upload attempt IDs, and server timestamps are excluded. An existing matching idempotency record resolves to its original result and BlobRef; an unnecessary retry upload remains an orphan for GC. Shared fixtures cover identical file retries with different allocated keys and a genuinely changed file under the same idempotency key.”

### ADV-U54-09 — Publish a CLI seed input/output contract

- **Severity:** medium
- **Location:** UI e2e convention, line 167; cli ownership in Structural Seed.
- **Problem / compliant pair:** Unit A implements cli seed --scenario demo and prints human-readable account and topic identifiers. Unit B implements Playwright fixtures around cli seed --fixture FILE --json and expects named principal, topic, version and cursor handles. Both seed exclusively through application commands and create a fresh DB per test. They cannot invoke or consume each other at integration because no shared command or fixture schema exists.
- **Impact:** The agreed e2e profile cannot reproducibly initialize its browser scenarios without story-specific seed adapters.
- **Concrete tightened convention text:** “One shared e2e fixture helper invokes a documented, versioned CLI seed protocol. Fix the command, target-database configuration, fixture schema and machine-readable result schema before feature e2e stories. Return named principal/topic/content handles, resulting versions, and final ledger position; never rely on scraping prose or on implicit ID allocation order. Seed commands continue to use AD-2. Scenario extensions use this protocol rather than adding separate seed paths.”

### ADV-U54-10 — Isolate fake state as well as DB state

- **Severity:** medium
- **Location:** UI e2e convention, line 167; test-only composition-root configuration.
- **Problem / compliant pair:** Unit A supplies one process-global scripted FakeModelPort and FakeClockPort, while allowing each test to select a fresh database. Unit B runs parallel Playwright scenarios whose fixtures assume independent scripted responses and times. Both comply with the explicit fake-adapter and new-DB rules. One test nevertheless consumes another test response or advances its clock, because neither mutable adapter state nor the serving application is isolated by the DB boundary.
- **Impact:** AI scenarios and timestamps become nondeterministic despite per-test databases, undermining the stated reproducible e2e strategy.
- **Concrete tightened convention text:** “Each e2e test owns its database, application instance, and fake model/clock state, or all three are explicitly namespaced by one test identity. Scripted fake responses and clock control use one shared test-only scenario configuration contract and are reset for each test. Production composition roots cannot activate this interface or fake adapters. Parallel tests must not share mutable fake state.”

### ADV-U54-11 — Specify executable dispatch inside the one app image

- **Severity:** medium
- **Location:** Container convention, line 168; Structural Seed Dockerfile/Compose.
- **Problem / compliant pair:** Unit A installs /app/server, /app/daemon, and /app/cli and chooses ENTRYPOINT /app/server. Unit B treats server, daemon, and cli as dispatcher subcommands and sets Compose command to cli seed or daemon. Both provide the required one image and three commands, but Compose supplies its command as arguments to the entrypoint: server receives cli arguments instead of executing CLI. The same split prevents the e2e seeder or daemon from starting.
- **Impact:** Independently implemented packaging and orchestration cannot launch the agreed composition roots.
- **Concrete tightened convention text:** “Fix one image command contract: install the composition-root executables at /app/server, /app/daemon, and /app/cli; set no ENTRYPOINT and default CMD to /app/server. Compose and docker-run overrides use the absolute executable path, followed by that executable arguments. Production, daemon, operational CLI, and e2e seeding use this identical layout. Document one shared configuration source for database and blob endpoint settings.” A documented dispatcher with the equivalent fixed interface is an alternative, but it must be chosen once, not separately by packaging and Compose stories.

### ADV-U54-12 — Reconcile the consuming canonical contracts

- **Severity:** medium
- **Location:** AD-1 Rule, line 65; AD-15 and resolved Deferred rows; consuming SPEC Constraints/Open Questions and CONVENTIONS.md Dependency Rule.
- **Problem / conflicting units:** The spine now permits the web-to-application dependency only under server, but CONVENTIONS.md still specifies ssr. SPEC declares itself and its companions the complete canonical contract, still enumerates only AD-1–AD-14 as binding, and still lists UI framework, realtime transport, and large-object storage as open DF-1/4/5 decisions. A workspace/gate unit following that companion rejects the web unit implementing the updated feature; ticket authors are simultaneously told the technologies are adopted and awaiting selection. This is an introduced producer/consumer inconsistency, not a demand to retain legacy behavior.
- **Impact:** The handoff cannot be implemented against all declared canonical documents without choosing an undocumented precedence or reopening completed decisions.
- **Concrete fix:** Update CONVENTIONS.md new-initiative dependency guidance to server, or explicitly scope its old ssr rule to legacy code and give the new spine precedence. Update SPEC architecture binding to AD-1–AD-15. Close DF-1/4/5 with references to D53/D55/D56; retain unresolved host/HTTPS/provider choices and adapter timing as separate remaining decisions. Clarify D52 demo-time PG+memory conformance versus later Turso support. Do not restore the old feature alias or reopen the adopted technologies.

## Handoff

Before independently splitting the affected stories, integrate the tightened contracts above into the spine and its actual consuming companions. Future verification should exercise ordered replay/live delivery and external-writer commits, permission-loss purging, query checkpoint barriers, shared frame dispatch, attachment retry identity and GC/commit races, parallel fixture isolation, and all three image commands. Those checks are recommendations for implementation ownership, not checks exercised in this review.
