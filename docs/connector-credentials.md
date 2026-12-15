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
  fake Slack host of the e2e profiles has been exercised: compatibility with
  the real Slack service is checked separately (deferred-work).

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

**Guard.** Do not set `IDEAPOT_CONNECTORS_CONFIG` for any deployment outside the e2e compose profiles before epic-connector-inputs entry 5 (the AI-context and external-delivery exclusion) is done. Until then nothing stops claims, concepts or official records that cite connector material from entering AI context and external-delivery candidates, so the override above is a reference for the finished feature, not a deployment instruction.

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

## Not covered yet

Per-member credentials, OAuth redirect flows, vault integration, base64 or other
transformed reflections of the secret, real provider 401/403 classification and
non-Linux platforms are listed in `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`.
