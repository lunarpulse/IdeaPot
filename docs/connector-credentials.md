# Connector credentials: who owns them, where they live, how to rotate them

IdeaPot reads documents and conversations from external connections (web
documents, Git documents and Slack conversations).
A connection that needs a credential gets it from a **secret file the operator
owns**. The product never stores, shows, logs or asks for the value.

## Ownership

- The **operator** (whoever deploys IdeaPot) owns every connection secret. A
  secret belongs to a connection, not to a member: every member who may use the
  connection fetches with the same credential, so the provider-side permission
  of that credential is the ceiling of what any member can import.
- There is no web page, CLI command or API to enter, show or rotate a secret.
  Per-member delegated credentials, OAuth redirect flows, encrypted storage in
  the product database and per-topic vaults are not offered.
- The daemon and scheduled jobs never use a connection secret; only a member's
  preview, **Register online material**, **Register as unconfirmed** and
  **Import again** do.

## Configuration

`IDEAPOT_CONNECTORS_CONFIG` names a versioned JSON file (version **4**; an
older file stops startup). Each connection says how it authenticates and
names a secret **file**, never a value:

```json
{ "version": 4, "basis": "fixture", "connections": [
  { "id": "docs", "kind": "web", "label": "Team docs",
    "boundary": "connection_internal", "network": "private",
    "origins": ["https://docs.example.org"],
    "auth": { "scheme": "bearer", "secret_file": "docs-token" } },
  { "id": "public", "kind": "web", "label": "Public web",
    "boundary": "public_web", "network": "public",
    "origins": ["https://www.example.org"],
    "auth": { "scheme": "none" } } ] }
```

- `auth` is required: `{"scheme":"none"}` or
  `{"scheme":"bearer","secret_file":"<name>"}`. A missing `auth`, another scheme
  and a name outside `^[a-z0-9][a-z0-9._-]{0,63}$` (no path separators, no
  leading dot) stop startup. Teams client credentials arrive with their own
  config version.
- `bearer` over an `http` origin stops startup unless the connection says
  `"allow_http_credentials": true`. That flag exists for the e2e fake source
  only; production origins use `https`.
- `IDEAPOT_CONNECTOR_SECRETS_DIR` names the directory that holds the files. It
  is required when at least one connection is `bearer`; unset or not a
  directory, or a directory its group or others can write to (`mode & 0o022`;
  `0755`, `0750` and `0700` are fine, `0775`, `0777` and a sticky `1777` such as
  `/tmp` are not), stops startup with a fixed sentence
  (`IDEAPOT_CONNECTOR_SECRETS_DIR must not be writable by its group or by others`
  for the last case), and unset or not a directory stops it with
  `IDEAPOT_CONNECTOR_SECRETS_DIR must name a directory when a connector needs credentials`.
  The directory handle opened at startup is judged again on **every** read: a
  directory that becomes writable by group or others afterwards makes the read
  fail as `The connection has no usable credentials`.
  A secret **file** that is missing or unusable does **not** stop startup (see
  below), so a late deployment or a rotation in progress is allowed.

Startup errors name the connection id only, never a value or a path.

### A Git connection

A `git` connection reads Markdown and text documents from a GitHub-compatible
REST API. It takes `api_base` and `repositories` instead of `boundary` and
`origins`, and the same `auth` and `network`:

```json
  { "id": "handbook", "kind": "git", "label": "Team Git host", "network": "private",
    "api_base": "https://git.example.org/api/v3",
    "repositories": ["team/handbook"],
    "auth": { "scheme": "bearer", "secret_file": "handbook-token" } }
```

- Create the token at the Git host with read access to the contents of the
  listed repositories and nothing else (on GitHub, a fine-grained token with
  `Contents: read` and `Metadata: read` on exactly those repositories). A
  token can read more than `repositories` lists; IdeaPot still refuses every
  repository outside the list and every path a topic's grant does not allow
  (`admin connector-scope grant … --repository owner/name [--path-prefix
  /docs/]`), but a leaked token is as wide as the host made it.
- `api_base` is `http` or `https`, names a domain (no IP address, user name,
  query or fragment) and has no trailing `/`; GitHub Enterprise Server uses
  `https://<host>/api/v3`. Redirects are not followed: a renamed repository
  is fixed in the configuration, not by the host.
- `bearer` over `http` needs `"allow_http_credentials": true`, which exists
  for the e2e fake host only.
- Wiring, file rules, rotation, revocation and `ideapot-cli connectors check`
  are the same as for a web connection. The e2e profiles install a baseline
  `fake-git-token` before any spec runs (`e2e/global-setup.ts`), so the check
  reports the Git connection whichever spec runs first; the Git spec replaces
  it with a random token of its own.

### A Slack connection

A `slack` connection reads one thread or one time window of an allowed
channel through the Slack Web API (`conversations.info`,
`conversations.replies`, `conversations.history`, `users.info`; display names
only). It takes `api_origin` and `workspace_url` and a `bearer` credential:

```json
  { "id": "workspace", "kind": "slack", "label": "Team Slack", "network": "public",
    "api_origin": "https://slack.com",
    "workspace_url": "https://example.slack.com",
    "auth": { "scheme": "bearer", "secret_file": "slack-bot-token" } }
```

- `api_origin` is an origin (domain host, no IP address, no path); the real
  Slack service is `https://slack.com`. `workspace_url` is an `https` origin
  used only to build the permalinks members read as text: it is never fetched.
  `auth` must be `bearer` (`none` stops startup with
  `connector {id}: a Slack connection needs a bearer credential`).
- Create a Slack app and give its **bot token** these scopes and no others:
  `channels:read`, `groups:read`, `channels:history`, `groups:history` and
  `users:read`. Do not add `users:read.email`, `chat:write` or any `im:*` /
  `mpim:*` scope: without them the provider itself cannot return a direct or
  group direct message, which is the first line of defence behind IdeaPot's
  own refusal of those.
- **Invite the bot to each channel** a sharing administrator will allow
  (`/invite @bot`). IdeaPot reads a channel only when the bot is a member **and**
  the topic has a grant for that channel
  (`admin connector-scope grant … --channel C0123ABCD`); a channel the bot
  has not joined is `The source denied access` even when it is public.
- A bot token can read every channel the bot joined, so the provider-side
  membership is the ceiling of what any member can import. Revoking a grant
  stops new previews and registrations for the topic at once. Removing the
  bot from the channel stops every content read, but while the topic's grant is
  active a member can still preview the resulting `The source denied access`
  answer and register it as an unconfirmed material: revoke the topic's grant
  to stop both.
- Wiring, file rules, rotation, revocation and `ideapot-cli connectors check`
  are the same as for a web connection. The e2e profiles install a baseline
  `fake-slack-token` before any spec runs (`e2e/global-setup.ts`). Only the
  fake Slack host of the e2e profiles has been exercised (the Git adapter
  likewise only against the fake Git host): compatibility with the real GitHub
  and Slack services is checked by the live connection check (ticket 11.14,
  below).

## Wiring the files

**Directory mount (recommended; the e2e profiles use it).** Mount a directory
at `/run/secrets/ideapot-connectors` read-only and set
`IDEAPOT_CONNECTOR_SECRETS_DIR` to it. Replacing a file in the host directory
with `mv` is visible to the container at the next fetch. A production `app`
override:

```yaml
# docker-compose.override.yml (not committed)
services:
  app:
    environment:
      IDEAPOT_CONNECTORS_CONFIG: /config/connectors.json
      IDEAPOT_CONNECTOR_SECRETS_DIR: /run/secrets/ideapot-connectors
    volumes:
      - ./secrets:/run/secrets/ideapot-connectors:ro
```

**Guard.** Do not set `IDEAPOT_CONNECTORS_CONFIG` for any deployment outside the e2e compose profiles before epic-connector-inputs entry 5 (the AI-context and external-delivery exclusion) is done. Until then nothing stops claims, concepts or official records that cite connector material from entering AI context and external-delivery candidates, so the override above is a reference for the finished feature, not a deployment instruction. Entry 5 (ticket 11.5) is done; the one use of this override on the pilot profile before the real pilot (ticket 16.1) is the temporary live connection check of ticket 11.14, with test connections and synthetic data only (see "Live connection check (ticket 11.14)" below).

Keep `./secrets/` out of Git (`/secrets/` is in `.gitignore`) and out of the Docker build context (`secrets` is in `.dockerignore`, because the image build copies the repository).

**Compose `secrets:`.** A top-level `secrets: { docs-token: { file: ./secrets/docs-token } }`
with the service's `secrets:` list and `IDEAPOT_CONNECTOR_SECRETS_DIR=/run/secrets`
also works, but Docker bind-mounts each secret as a single file: a host-side
`mv` over the file is **not** seen by the container (the mount keeps the old
inode). Rotate such a secret by overwriting the file in place (a reader that
catches a half-written value is denied once and succeeds on the next fetch) or
by `docker compose up -d --force-recreate app`. Use the directory mount when you
want restart-free rotation.

**Kubernetes.** Mount a `Secret` volume with `defaultMode: 0440`; the
`..data` symlinks of the volume are followed as long as they stay inside the
directory.

## File rules

The file is read again for **every** fetch (no cache, no watching, no restart).
The file is **opened first** (symlinks are followed; the open is non-blocking, so
a FIFO swapped in neither blocks nor counts) and every check judges the **open
handle**: its real path must be **inside** the canonical secrets directory (a
link that leaves the directory is refused, and so is a path or directory swapped
between a check and the open); it must be a regular file; its mode grants **no
group write and nothing to others** (`0600`, `0640`, `0440` and `0400` pass,
`0644` fails); its size is 1 to 8192 bytes. At most 8193 bytes are read, one
trailing `\n` or `\r\n` is removed, and the rest must be visible ASCII
(`0x21`–`0x7E`: no space, control or non-ASCII character, which also blocks
header injection). A file the operator replaces by `mv` while a read is under
way is read as the complete old value. The container currently runs as root, so a
host file owned by root with mode `0600` is readable. The store works on Linux
only.

## Using the secret

- One fetch (preview, registration, import) reads the file **once**, after the
  member is authorized, a replay is ruled out, the address passed the policy
  check and the shared fetch limits admitted the request; a refused request
  reads nothing and sends nothing.
- The value is sent only as `Authorization: Bearer <value>`, marked sensitive,
  and only to the connection's allowed origins: every redirect hop is checked
  again, so a redirect out of the connection is refused with no request to the
  target. The value is never put in a URL, a query or a body.
- A response that carries the value back verbatim in its body is an **invalid
  response** and nothing of it is kept. The final address, and every redirect
  target, are checked for the value in its plain form and in common encodings
  (hex in both cases and with `:`, `-` or space between bytes; percent-encoded;
  base32 and base64, whole and at each byte alignment), after percent-decoding
  to a fixed point (up to four rounds): such a hop is never requested. After a
  rotation retry, the old and the new value both stay forbidden in every hop
  and in the answer. Encoded forms shorter than 8 characters are not looked for,
  so a very short secret is only matched verbatim: use a long random token.
- The provider's `ETag` is free text a provider could use to reflect a value in a
  form no list can close, so on a connection that authenticates it is **not
  used**: the stored and displayed version is the content digest
  (`Version kind: content digest`). Connections without credentials keep the
  ETag. Re-encoded echoes inside a document body are not detected (deferred).
- An address the member types that already carries the credential in any of
  those forms is refused like any address outside the allowed sources (nothing
  is requested, shown or recorded).
- One monotonic time limit (`web.timeout_ms`) covers the secret reads and both
  requests together. A secret file that cannot be read in time is
  `The connection has no usable credentials`; a re-read or retry that would run
  past the limit is skipped or cut, so a denial can end as
  `The source did not answer in time`.
- The secret is not cached: it lives for the one fetch.

## What members see

| Situation | Preview | Registration |
|---|---|---|
| File missing or unusable | `Could not fetch: The connection has no usable credentials.` (no request sent) | **Register online material** refuses (`The document could not be fetched again: …`); **Register as unconfirmed** records an unconfirmed material (`Unconfirmed: The connection has no usable credentials`) |
| Provider denies (401, 403) | `Could not fetch: The source denied access.` | same pattern with `The source denied access` |
| Provider reflects the value in a 200 | `Could not fetch: The source sent a response that could not be read.` | nothing stored |

A denial reads the file once more. If the value **changed** (you rotated it
while the request was in flight), the fetch is tried **once** more with the new
value inside the same admission and the same time limit; an unchanged value is
not retried, and a second denial is final. This is the one exception to "no
automatic retry". The text of every failure is a fixed sentence: nothing the
provider sent (status text, headers, body) is shown or stored.

## Rotation

1. Write the new value to a **new file in the same directory** (not a temporary
   file elsewhere) with mode `0600` or `0640`.
2. `mv` it over the old name (an atomic rename). The next fetch uses it; fetches
   already in flight finish with the value they read and are never cancelled.
3. Check: `ideapot-cli connectors check` (see below).
4. **Then** revoke the old value at the provider. A fetch in flight that still
   presents the old value is retried once with the new one.

## Revocation and leaks

1. Revoke the leaked value at the provider.
2. Replace the file (rotation steps 1–2). Until then members see
   `The source denied access`.
3. Run `ideapot-cli connectors check`.

## Diagnosis: `ideapot-cli connectors check`

Reads `IDEAPOT_CONNECTORS_CONFIG` and `IDEAPOT_CONNECTOR_SECRETS_DIR` and prints
one fixed line per connection, never a value, length, hash, prefix or path:

```text
docs: credential ready
public: no credential needed
other: no credential — permissions too open (allow owner and group read only)
```

The reasons are `file not found`, `outside the secrets directory`, `not a
regular file`, `permissions too open (allow owner and group read only)`,
`empty`, `larger than 8192 bytes`, `contains characters other than visible
ASCII` and `cannot be read`. Exit status: **0** every credentialed connection is
ready, **1** one is not (or the secrets directory is unusable), **2** a usage or
configuration error (the command takes exactly `check`; unknown flags and extra
arguments are refused).

## What is never recorded

The secret, its length, hash or prefix, and the secret file's name or path are
in no ledger event, content store, receipt, response, notification, log, span,
metric label, error text, CLI output or page. Provider error bodies, headers
and status text are never stored or shown. The request digest that makes a
registration idempotent does not contain the secret, so retrying the same
request after a rotation replays the original receipt without fetching.

`RUST_LOG=trace` also stays free of it: the connector code creates no span and
no log field of its own, the header is marked sensitive (`reqwest` and `hyper`
print it as `Sensitive`) and the value cannot be formatted (the type has no
`Display`, serialization, `Clone` or equality; its `Debug` is
`ConnectorSecret([redacted])`). Limits: an **external** OpenTelemetry collector
or proxy configuration is outside IdeaPot's control, and the server's own
OpenTelemetry request spans record only method and path. A global span-attribute
filter that drops `authorization`, `cookie` and `url.*` keys is a separate
follow-up (deferred-work).

## Live connection check (ticket 11.14)

Every connector test so far ran against the fake Git host and the fake Slack
workspace of `connector-fake`. Ticket 11.14 confirms the adapters against the real
GitHub and Slack services, with a **test** repository and a **test** channel and
synthetic text only, and records where the real services behave differently. The
checklist, the wiring of the uncommitted override (`secrets/docker-compose.live.yml`,
`IDEAPOT_PILOT_EXTRA_COMPOSE_FILES`, the connection file and secret files under the
git-ignored `secrets/`), the read-only provider probes and the commands that check
logs and ledger are in [connector-live-check.md](connector-live-check.md). This
section holds the **execution record**.

The record below is an **unfilled template**: every `<operator>` is unobserved and
nothing here is a pass. The evidence is what was observed when the real services
answered, by an agent or by the operator, signed by the user once; the product cannot
verify it.

### Who runs it

- An agent may run and observe every machine step of the check (see
  [connector-live-check.md](connector-live-check.md)); the operator may run them
  instead. `run-by` says which: `agent` or `operator`.
- The user supplies first: the test repository and a token with `Contents` and
  `Metadata` read, and a Slack bot token with `channels:read`, `groups:read`,
  `channels:history`, `groups:history` and `users:read`.
- The user signs the record once: `user-signed` is an ISO date, not in the future. An
  agent never fills it. A record without it is complete as a run and is not a pass.
- A browser observation is made in a real browser engine the agent drives, with the
  internal CA in that browser's trust store and a pilot test account. An HTTP client is
  not a browser check.
- A rehearsal on a throwaway host does not count for the pilot host.

### Rules for the record

- Test repository and test channel only. Never write a token, secret, signing secret,
  webhook URL, installation or app id, repository name, channel id, user name, message
  text or permalink. Write yes/no answers, counts, status classes (`2xx`, `3xx`, `4xx`,
  `5xx`), Slack `error` words, the product's fixed sentences and ISO dates.
  `scripts/check-connector-override.sh` (run in `cargo xtask verify`) refuses a token-like
  string anywhere in tracked files and a provider identifier in this file.
- Record what you observed, not what you expect. **Observed** means the scenario ran and
  you saw its result, whatever it was: `yes`, or `no` when it did not run or could not be
  seen, `not-triggered` (the service could not be made to produce it; never exhaust a
  quota on purpose) or `not-applicable` (it cannot exist on the real service); the last
  two need a one-line reason in the last column and are not a pass for that row. A row you
  did not run stays `<operator>`. Whether the result differs from the fake is **Differs**,
  not **Observed**.
- **Shown** is IdeaPot's fixed sentence or reason name. **Provider** is the status class
  or Slack `error` word from a read-only probe, or `-`. **Differs** is `yes` when the
  real service behaved differently from the fake host (a different status, shape,
  reason, ordering or a missing field), else `no`; every `yes` has a row in the
  differences table.
- Run by (`agent` or `operator`): `<operator>`. Operator (initials or pseudonym, or
  `none` when an agent ran it): `<operator>`. Dates (ISO `YYYY-MM-DD`): GitHub run
  `<operator>`, Slack run `<operator>`, cleanup `<operator>`.
- Signed by the user on (ISO `YYYY-MM-DD`, filled by the user only, `user-signed`):
  `<user>`.

### Scenario results

GitHub (connection `live-git`):

| ID | Scenario | Observed | Shown | Provider | Differs | Difference id / note |
|---|---|---|---|---|---|---|
| G1 | Branch document registered: pinned commit, Tracking, connection-internal boundary, repo and path as origin | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G2 | Same file by tag: pinned, Not tracked | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G3 | Same file by full commit SHA: pinned, Not tracked | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G4 | Refresh unchanged, and after an other-file commit: nothing newer | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G5 | Upstream change on the tracked branch is the newest version; compare; adopt | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G6 | Change that arrives through a merge commit counts as newest | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G7 | Reviewed commit no longer on the branch: Reviewed version unavailable, not an access loss (provider: status class and the compare `status` word) | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| G8 | Path deleted or renamed: access loss; restored when put back | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G9 | Token loses the repository: access loss and the sentence shown | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| G10 | Path outside the grant prefix refused before any request | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G11 | Repository not in the connection list refused | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G12 | Renamed repository: redirect not followed, nothing recorded | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| G13 | Symbolic link path: reason shown | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G14 | Submodule, directory and LFS pointer: one reason each | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G15 | File over 1 MiB: size reason | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G16 | Non-text extension: reason | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| G17 | Redirect to a private address refused (not expected from the real host; the refusal is covered by the fake adapter tests) | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| G18 | Rate limit or transient failure shown as its fixed reason | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |

Slack (connection `live-slack`):

| ID | Scenario | Observed | Shown | Provider | Differs | Difference id / note |
|---|---|---|---|---|---|---|
| S1 | Thread of the public channel: channel name, Public channel boundary, counts, display names, scope as origin, digest as version | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S2 | Time window: top-level messages only, replies counted, window ends inclusive | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S3 | Thread of the private channel: Private channel boundary | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S4 | Refresh unchanged: nothing changed | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S5 | Edited message and new reply: newest version; adopt | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S6 | Display name or channel name changed: newer version | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S7 | First message with replies deleted (tombstone) and a reply deleted: newer version, not access loss | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S8 | First message with no replies deleted: access loss | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S9 | Bot removed from the public and from the private channel: access loss; restored on re-invite | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| S10 | Public channel the bot never joined: refusal shown | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| S11 | Agreeing message and a reaction are not promoted: only Material event types added | `<operator>` | - | - | `<operator>` | `<operator>` |
| S12 | No provider identifier in the preview or the stored text | `<operator>` | - | - | `<operator>` | `<operator>` |
| S13 | Real notation (mention, channel link, labelled link, escapes, emoji, file, app message, edit mark, join message) normalised | `<operator>` | - | - | `<operator>` | `<operator>` |
| S14 | Thread or window larger than one page (cursor path) | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| S15 | Rate limit shown as its fixed reason | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| S16 | The five bot scopes are enough for all four calls | `<operator>` | - | `<operator>` | `<operator>` | `<operator>` |
| S17 | Permalink form equals Slack's own Copy link form | `<operator>` | - | - | `<operator>` | `<operator>` |
| S18 | Thread link or window of a channel not granted to the topic: refused before any request, nothing recorded | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |

Both services:

| ID | Scenario | Service | Observed | Shown | Provider | Differs | Difference id / note |
|---|---|---|---|---|---|---|---|
| B1 | Rotation: new file moved over the old name, `connectors check` ready, next fetch works with no restart | GitHub | `<operator>` | - | - | `<operator>` | `<operator>` |
| B1 | same | Slack | `<operator>` | - | - | `<operator>` | `<operator>` |
| B2 | After the old secret is revoked: the provider refuses it, and IdeaPot shows The source denied access when the old file is put back | GitHub | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| B2 | same | Slack | `<operator>` | `<operator>` | `<operator>` | `<operator>` | `<operator>` |
| B3 | Unconfirmed registration with a refused token is never evidence | GitHub | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| B3 | same | Slack | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| B4 | Unreachable host: fixed reason, nothing recorded | Git kind | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |
| B4 | same | Slack kind | `<operator>` | `<operator>` | - | `<operator>` | `<operator>` |

Logs and ledger (commands in [connector-live-check.md](connector-live-check.md), section 6; answer `yes` only when every
count is `0` and event types are as expected):

| ID | Check | Observed (yes/no) | Note (counts only) |
|---|---|---|---|
| L1 | Logs of app, daemon and proxy hold no secret value, token prefix, provider identifier shape, channel id, repository name or workspace host | `<operator>` | `<operator>` |
| L2 | Ledger events hold no token prefix and no Slack user, bot or team id shape; a registration adds only Material event types | `<operator>` | `<operator>` |
| L3 | Stored conversation text and the pages hold no mention form and no provider identifier | `<operator>` | `<operator>` |
| L4 | CLI output (`connectors check`, `admin connector-scope list`) holds only fixed lines and your grants | `<operator>` | `<operator>` |

### Differences table

One row per behavior of the real service that differs from the fake host and fake
workspace. The rows below are the **open assumptions** earlier tickets recorded without
being able to settle them against a real service; the operator fills **Real behavior**
(no identifiers) and marks each row `same`, `differs` or `not-observed`; add rows `D-n`
for anything new. **The fixture and adapter-test column is the agent's**: after the
operator returns this table, the agent adds a fake-host fixture and an adapter test for
every `differs` row and makes the adapter match, and writes the test names here.
Anchors (a file with a line number): **DW** = `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`; **GP**,
**GV**, **SP** = `story-connector-git-plan.md`, `story-connector-git-versions-plan.md`,
`story-connector-slack-plan.md` in `_bmad-output/initiative-ideapot-shared-context/epic-connector-inputs/`.

| Id | Scenarios | Fake behavior (assumption) | Real behavior | Verdict | Fixture and adapter test to add (agent, after the run) | Where recorded |
|---|---|---|---|---|---|---|
| D-1 | G1-G3 | The reference resolves through `commits/heads/{branch}`, `commits/tags/{tag}` and `commits/{sha}`; the file is read at `contents/{path}?ref={sha}` | `<operator>` | `<operator>` | `<agent>` | DW:813, GP:214 |
| D-2 | G7 | A compare answer of 404, 422, `behind` or `diverged` (a 200 with that `status` word) means the reviewed commit is no longer on the branch; a host that hides access behind 404 would break it | `<operator>` | `<operator>` | `<agent>` | DW:833, GV:141, GV:185 |
| D-3 | G6 | `commits?sha=&path=&per_page=1` follows every parent of a merge, so a change that arrives through a merge is the newest | `<operator>` | `<operator>` | `<agent>` | DW:834, README.md:2659 |
| D-4 | G13 | A symbolic link in the repository is answered with a `type` other than `file` and refused; a host that follows links and answers `type: file` cannot be told apart | `<operator>` | `<operator>` | `<agent>` | DW:814 |
| D-5 | G14, G15 | Submodule, directory and LFS pointer answers, and `encoding: none` for a file over 1 MiB, have the shapes the fake sends (the real host may answer a file over 1 MiB with a 403 instead, which would read as an access denial) | `<operator>` | `<operator>` | `<agent>` | DW:815, DW:816, GP:186 |
| D-6 | G9, G11 | 401 and 403 are an access denial and 404 is no document; a private repository the token cannot see is not told apart from a missing one | `<operator>` | `<operator>` | `<agent>` | GP:249 (item 10), DW:833 |
| D-7 | G18 | A 403 with `x-ratelimit-remaining: 0` or a 429 is a rate limit; a secondary rate limit may answer 403 or 429 without that header | `<operator>` | `<operator>` | `<agent>` | GP:74, `crates/adapters/src/connector/git.rs:541` |
| D-8 | G12 | A renamed repository answers with a redirect, which is not followed and is an unreadable answer | `<operator>` | `<operator>` | `<agent>` | GP:249 (item 10), DW:820 |
| D-9 | G1 | The shared client's headers (`User-Agent: IdeaPot-connector/1`, `Accept: application/vnd.github+json`, no API version header, identity encoding) are accepted by the host | `<operator>` | `<operator>` | `<agent>` | `crates/adapters/src/connector/web.rs:213`, GP:186 |
| D-10 | G1 | A token with `Contents: read` and `Metadata: read` on one repository is enough for every request | `<operator>` | `<operator>` | `<agent>` | this file, A Git connection |
| D-11 | S1, S2 | The shapes of `conversations.info`, `.replies`, `.history` and `users.info` answers (fields, types, `is_member`, `is_private`, `is_im`, `is_mpim`) are those of the fake | `<operator>` | `<operator>` | `<agent>` | DW:839, SP:46, SP:240 |
| D-12 | S7-S10 | The `ok: false` codes for a deleted message, a removed bot and a channel the bot never joined map to the fixed reasons: `not_in_channel`, `channel_not_found`, `thread_not_found`, `message_not_found` and the other listed codes | `<operator>` | `<operator>` | `<agent>` | SP:56, DW:839, `crates/adapters/src/connector/slack.rs:312` |
| D-13 | S9, S10 | A public channel the bot is not in answers `conversations.info` with `is_member: false` (denied); a private one answers a not-found error | `<operator>` | `<operator>` | `<agent>` | SP:49, `crates/adapters/src/connector/slack.rs:206` |
| D-14 | S7, S8 | A deleted first message that still has replies stays as a `tombstone` subtype message; one with no replies disappears, which is an access loss | `<operator>` | `<operator>` | `<agent>` | SP:81, SP:275, `crates/adapters/src/connector/slack.rs:833` |
| D-15 | S15 | HTTP 429 with `Retry-After`, or `ratelimited`, is a rate limit and is not waited on | `<operator>` | `<operator>` | `<agent>` | DW:839, SP:56 |
| D-16 | S16 | The five bot scopes are enough for the four calls on public and private channels | `<operator>` | `<operator>` | `<agent>` | DW:839, this file, A Slack connection |
| D-17 | S13 | The notation rules (mentions, channel links, labelled links, escapes, special mentions, file shares, app messages, subtypes) cover what real messages contain | `<operator>` | `<operator>` | `<agent>` | SP:52, `crates/adapters/src/connector/slack.rs:829` |
| D-18 | S2 | `oldest`, `latest` and `inclusive=true` select the window the member chose, on `ts` microsecond precision | `<operator>` | `<operator>` | `<agent>` | SP:47, SP:46 |
| D-19 | S14 | The page size the adapter asks for (at most 200) and the cursor shape are accepted for the app's tier | `<operator>` | `<operator>` | `<agent>` | `crates/adapters/src/connector/slack.rs:57`, DW:839 |
| D-20 | S1, S6 | The display name comes from `profile.display_name`, then `real_name`, then `name`; an unknown user reads as Unknown member | `<operator>` | `<operator>` | `<agent>` | SP:51, `crates/adapters/src/connector/slack.rs:796`, DW:846 |
| D-21 | S17 | A permalink built as `{workspace_url}/archives/{channel}/p{ts without the dot}` equals the form Slack gives | `<operator>` | `<operator>` | `<agent>` | SP:47 |
| D-22 | B2 | A revoked or rotated-out token is refused with 401/403 or a Slack `invalid_auth` or `token_revoked` code, which the adapters read as an access denial | `<operator>` | `<operator>` | `<agent>` | this file, Not covered yet; SP:56 |
| D-23 | B4 | An unresolvable host is a provider error (could not be reached) and records nothing | `<operator>` | `<operator>` | `<agent>` | GP:74 |

### Pass rule

The live step passes only when **all** of these hold, observed by the agent or the operator:

1. Every row of the scenario tables is `yes`, except G17 (probably `not-applicable`) and
   the rows G18, S14, S15 that may be `not-triggered`, each with its reason; no row is
   `<operator>`.
2. G1, G5 and S1 show documents and threads within the allowed scope registered with
   origin, version and boundary; G5 and S5 show an upstream change as the newest version;
   G8, G9, S8 and S9 show revoked permission as access loss.
3. B2 is `yes` for GitHub and for Slack: after the rotation the old secret is refused.
4. L1 to L4 are `yes`: logs and ledger contain no secret and no provider identifier.
5. Every `differs = yes` row has a difference row with the real behavior written in, and
   the verdict of every difference row is filled (`same`, `differs` or `not-observed`).
6. Cleanup is done (section 7 of the live check): tokens revoked, files removed, the
   pilot has no connector configured, `git status --porcelain` shows only this file, and
   `bash scripts/check-connector-override.sh` exits 0.
7. The record names who ran it (`run-by`) and the dates above, and the user has signed it
   (`user-signed`). An unsigned record is complete as a run and is not a pass.

A difference is **not** a failure of the live check: it is the result the check exists to
find. A row that was not observed is a `no`, and `no` is not a pass.

### Where this is recorded, and what follows

Fill this section in place in `docs/connector-credentials.md` and commit it; it holds no
identifier, secret or message text. The differences table goes to the follow-up (the file
itself is enough).

Ticket 11.14 **stays in progress after the live run**. The follow-up is the agent's:
for every difference marked `differs`, add a fixture to the fake host or workspace
(`e2e/fixtures/connector-git.json`, `e2e/fixtures/connector-slack.json`,
`crates/adapters/src/connector/fake_git.rs`, `fake_slack.rs`) and an adapter test
(`crates/adapters/tests/connector_git.rs`, `connector_git_track.rs`, `connector_slack.rs`)
so the adapter matches the real service, fill the last column of the differences table
with the test names, and run them. Only then is 11.14 done. It unblocks 11.12 (the
refactor sweep, which also waits for 11.13) and, after it, 16.1 (the real pilot).

## Not covered yet

Per-member credentials, OAuth redirect flows, vault integration, base64 or other
transformed reflections of the secret, real provider 401/403 classification (to be
settled by ticket 11.14, above) and non-Linux platforms are listed in
`_bmad-output/initiative-ideapot-shared-context/deferred-work.md`.
