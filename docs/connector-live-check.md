# Live GitHub and Slack connection check

Checklist for ticket 11.14: IdeaPot is connected to a **test** GitHub repository and a **test** Slack workspace, and
registration, refresh, access loss and secret rotation are run against the real services, recording every behavior that
differs from the fake host and fake workspace (`connector-fake`) that all earlier connector tests used. The record form is
in [connector-credentials.md](connector-credentials.md) (section "Live connection check (ticket 11.14)"); the override is
checked by `scripts/check-connector-override.sh`.

The committed record form is an **unfilled template**. Nothing here is a pass. The evidence is what was observed when the
real services answered, by an agent or by the operator, signed by the user once: the product cannot verify it.

## Who runs it

- An agent may run and observe every machine step of this check: the wiring, the registration, refresh, access-loss and
  rotation scenarios and the read-only provider probes. The operator may run them instead; the record says which with
  `run-by` (`agent` or `operator`). The connector tokens stay read-only, so they cannot make the provider-side changes of
  G5 to G12, S5 to S9 and B1/B2 (commits, deletions, renames, removing the bot, revoking or rotating a token): the user, or
  someone who administers the test resources, makes those changes while the agent observes.
- The user supplies first (see Before you start): the test repository and a token with `Contents` and `Metadata` read, and
  a Slack bot token with `channels:read`, `groups:read`, `channels:history`, `groups:history` and `users:read`.
- The user signs the record once: `user-signed` is an ISO date, not in the future. An agent never fills it. A record
  without it is complete as a run and is not a pass.
- A browser observation (what a member sees in the product) is made in a real browser engine the agent drives, with the
  internal CA in that browser's trust store and a pilot test account. An HTTP client is not a browser check.
- A rehearsal on a throwaway host does not count for the pilot host.

## Rules

- Use a **test** repository and a **test** Slack channel with synthetic text only. No real team document, message,
  customer or participant data goes into either service for this check, and the check runs before any real team material is
  imported into the pilot (ticket 16.1 comes after it).
- Never record a token, a secret, a signing secret, a webhook URL, an installation id or app id, a repository name, a
  channel id, a user name, a message text or a permalink: not in the record, a ticket, a commit, a chat or a log excerpt.
  Record yes/no answers, counts, status classes, the product's fixed sentences and dates. The repository name, channel
  ids, topic uuid and commit ids you type in commands are not secrets and may appear on a command line, but start the
  session with `unset HISTFILE` so they stay out of your shell history, and never copy them into the record.
- Record what you **observed**, not what you expect. A scenario you did not run stays `<operator>`. A scenario the service
  could not be made to produce is `not-triggered`; one that cannot exist on the real service is `not-applicable`, with one
  line saying why (no identifiers). Neither is a pass for that scenario.
- The connection secrets live only in files under the git-ignored `secrets/` directory (and, for scenario B1/B2, one copy of
  the old value in a mode `0700` directory outside the checkout), are typed with `read -s` (never put on a command line, in
  an environment file or in `.env`), and are revoked at the provider and deleted when the check is over.
- A warning, a refusal or an answer you did not expect is a **result**, not something to fix on the spot: write it down as
  it is. Do not change the product, the connection file or the provider's settings to make a row come out as expected.
- **Observed** means the scenario ran and you saw its result, whatever the result was. Whether the result differs from the
  fake is a separate answer (**Differs**).
- Run the commands in **bash** (`read -s`, process features and quoting follow bash). `curl` 7.55 or newer and `jq` are
  needed for the probes of section 5.

## 1. Before you start

- [ ] The user supplied the test repository and token, and the Slack bot token, as described in the two items below.
- [ ] Ticket 13.15 is done (the real host name and certificate are confirmed, [pilot-host-certificate.md](pilot-host-certificate.md))
  and 13.17 is done (`scripts/check-pilot-records.sh` passes on the filled [pilot-records.md](pilot-records.md)).
- [ ] The pilot profile of 13.2 runs on the pilot host (`scripts/pilot-release.sh status`,
  [pilot-operations.md](pilot-operations.md)) and you can sign in over HTTPS with a **pilot test account**. A second test
  account is useful for the unrelated-member checks but not required.
- [ ] A **sharing administrator** handle for the grant commands (the CLI's `admin sharing admin add --as <handle> --account
  <handle>` makes one) that is also a **member of the synthetic topic** (the CLI's `admin topic-member admit` admits one;
  without membership the grant fails with a generic request error), and the topic's uuid.
- [ ] The Guard of [connector-credentials.md](connector-credentials.md) is met: epic-connector-inputs entry 5 (ticket 11.5)
  is done, and this check sets `IDEAPOT_CONNECTORS_CONFIG` on the pilot only for the test connections below, for the length
  of the check.
- [ ] The pilot host reaches `https://api.github.com` and `https://slack.com` directly. The connector never uses a proxy
  (`no_proxy`), and it does not follow redirects.
- [ ] GitHub: a private test repository, and a **fine-grained token limited to that repository** with `Contents: read` and
  `Metadata: read` and nothing else ([connector-credentials.md](connector-credentials.md), A Git connection).
- [ ] Slack: a test workspace and an app whose **bot token** has exactly `channels:read`, `groups:read`, `channels:history`,
  `groups:history` and `users:read`, and no other scope ([connector-credentials.md](connector-credentials.md), A Slack
  connection). Three test channels: a **public** one and a **private** one, each with the bot invited (`/invite @bot`), and
  a second **public** one the bot has **not** joined.
- [ ] The checkout has `/secrets/` in `.gitignore` and `secrets` in `.dockerignore` (it does), and
  `bash scripts/check-connector-override.sh` exits 0 before you create anything.

## 2. Wire the test connections (never committed)

Everything the check adds lives under `secrets/`, which git and the Docker build context both ignore. Nothing under
`config/`, no `.env` line and no tracked compose file changes.

1. Create the directories and the two secret files. The values are typed without echo and never appear in a command line:

   ```bash
   umask 077
   install -d -m 0700 secrets secrets/connectors secrets/live
   read -rsp 'GitHub test token: ' v; printf '%s' "$v" > secrets/connectors/live-git-token; unset v; echo
   read -rsp 'Slack test bot token: ' v; printf '%s' "$v" > secrets/connectors/live-slack-bot-token; unset v; echo
   ```

2. Write `secrets/live/connectors-live.json` (version 4, [connector-credentials.md](connector-credentials.md)). Replace the
   angle-bracket parts; the file is local and may name the real repository and workspace. `live-unreachable` has no
   credential and a host name that never resolves (`.invalid`); it exists for scenario B4:

   ```json
   { "version": 4, "basis": "live-check", "connections": [
     { "id": "live-git", "kind": "git", "label": "Live check Git", "network": "public",
       "api_base": "https://api.github.com",
       "repositories": ["<owner>/<test-repository>"],
       "auth": { "scheme": "bearer", "secret_file": "live-git-token" } },
     { "id": "live-slack", "kind": "slack", "label": "Live check Slack", "network": "public",
       "api_origin": "https://slack.com",
       "workspace_url": "https://<test-workspace>.slack.com",
       "auth": { "scheme": "bearer", "secret_file": "live-slack-bot-token" } },
     { "id": "live-unreachable", "kind": "git", "label": "Live check unreachable host", "network": "public",
       "api_base": "https://unreachable.invalid",
       "repositories": ["nobody/nothing"],
       "auth": { "scheme": "none" } },
     { "id": "live-unreachable-slack", "kind": "slack", "label": "Live check unreachable Slack", "network": "public",
       "api_origin": "https://unreachable.invalid",
       "workspace_url": "https://unreachable.example.org",
       "auth": { "scheme": "bearer", "secret_file": "live-unreachable-token" } } ] }
   ```

   `live-unreachable-slack` needs a secret file that is not a real token (any visible-ASCII text; Slack connections require a
   credential): `printf '%s' 'not-a-real-token-for-an-unreachable-host' > secrets/connectors/live-unreachable-token`.

3. Write `secrets/docker-compose.live.yml`, the override. It is an extra Compose file for `app` only (the daemon never uses a
   connection secret), added through `IDEAPOT_PILOT_EXTRA_COMPOSE_FILES`, which `scripts/pilot-release.sh` appends after the
   two pilot files. Relative paths resolve against the checkout (the directory of `docker-compose.yml`):

   ```yaml
   services:
     app:
       environment:
         IDEAPOT_CONNECTORS_CONFIG: /run/secrets/ideapot-connector-config/connectors-live.json
         IDEAPOT_CONNECTOR_SECRETS_DIR: /run/secrets/ideapot-connectors
       volumes:
         - ./secrets/connectors:/run/secrets/ideapot-connectors:ro
         - ./secrets/live:/run/secrets/ideapot-connector-config:ro
   ```

4. Keep it out of git and prove it:

   ```bash
   git status --porcelain --ignored secrets          # prints only `!! secrets/`
   git ls-files secrets docker-compose.override.yml  # prints nothing
   bash scripts/check-connector-override.sh          # exit 0
   ```

   `check-connector-override.sh` fails (one `file:line: reason` per problem, never the matched text) when a live file is
   tracked or not ignored, when a tracked file holds a token-like string, or when a record document names a provider
   identifier. It runs again in `cargo xtask verify`.

5. Start `app` with the override and check the credentials. The value is read from the file only; the check prints one fixed
   line per connection:

   ```bash
   export IDEAPOT_PILOT_EXTRA_COMPOSE_FILES="$PWD/secrets/docker-compose.live.yml"
   scripts/pilot-release.sh compose up -d --no-deps --force-recreate app
   scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli connectors check
   ```

   Expect `live-git: credential ready`, `live-slack: credential ready`, `live-unreachable: no credential needed`,
   `live-unreachable-slack: credential ready` and exit 0. Any other line is the first result of the check: write it down.

6. Grant the test objects to the synthetic topic (a sharing administrator; the ids stay in your shell, not in the record):

   ```bash
   cli() { scripts/pilot-release.sh compose run --rm --no-deps -T app /app/cli "$@"; }
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-git --repository <owner>/<test-repository> --path-prefix /docs/
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-slack --channel <public channel id>
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-slack --channel <private channel id>
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-slack --channel <public channel without the bot>
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-unreachable --repository nobody/nothing
   cli admin connector-scope grant --as <admin> --topic <topic uuid> --connection live-unreachable-slack --channel C0123ABCD
   cli admin connector-scope list --as <admin> --topic <topic uuid>
   ```

## 3. Test content to prepare at the providers

GitHub, in the test repository (synthetic text only):

- `main` with `docs/live-check.md` (a few short paragraphs), `docs/other.md`, and `outside/outside.md` (outside the granted
  prefix `/docs/`).
- Special files under `docs/`: a symbolic link to `live-check.md`, a submodule path, a directory with a file in it, a Git LFS
  pointer file named `.md`, a text file over 1 MiB, and a `.rst` file.
- A tag on the first commit of `docs/live-check.md`, and a second branch `live-check` that you may force-push.
- A side branch that changes `docs/live-check.md` and is merged into `main` with a merge commit.

Slack, in the test workspace (synthetic text only):

- In the public and in the private channel: a thread with a first message, at least two replies from two test users, and a
  few top-level messages inside a time window of one hour, one of them with replies.
- Messages that use the real notations: a mention of a user, a link to a channel, a link with a label, `&`, `<` and `>`, an
  emoji shortcode, a small file share, an app or bot message, a message with an edit, and the join message the invitation
  makes. In one thread, a message that only says it agrees, with a reaction on it.

## 4. Checklist

Run each scenario in the S-05 **Register a material** forms of the synthetic topic, signed in as the test account. Fill one
row of the record form per scenario ([connector-credentials.md](connector-credentials.md), "Execution record") right after
you run it. Where a row says **probe**, use section 5 to read the provider's own answer without IdeaPot.

### GitHub (connection `live-git`)

- **G1** Preview and register `docs/live-check.md` on branch `main`: the preview shows the **Pinned commit**, the reference
  as **Tracking**, and a **Connection-internal document**; the registered material shows its repository and path as
  origin, the commit as version and that boundary.
- **G2** The same file by the **tag**: pinned to the commit the tag names, **Not tracked**, no **Refresh from source**.
- **G3** The same file by a **full commit SHA**: pinned, **Not tracked**.
- **G4** On the branch document, press **Refresh from source** with nothing changed, then after a commit that changed only
  `docs/other.md`: both say the source has the version this topic uses and nothing was changed.
- **G5** Commit a change to `docs/live-check.md` on `main`, then **Refresh from source**: **Latest at the source** shows the
  new commit as the newest version; **Compare with the newer version** shows the change; **Adopt this version** moves the
  reviewed commit.
- **G6** Merge the side branch (merge commit) into `main`, refresh: the change that arrived through the merge counts as the
  newest version.
- **G7** Register a document from branch `live-check`, force-push that branch so the reviewed commit is no longer on it,
  refresh: **Reviewed version unavailable at the source**, and the stored copy and its citations stay (not an access loss).
  **probe** the compare answer for the old commit (status class and its `status` word, which is `diverged` or `behind` with
  a 200).
- **G8** Delete `docs/live-check.md` on the tracked branch (and in another run rename it), refresh: an **access loss** for
  the registrant. Put the file back and refresh: access is restored.
- **G9** In GitHub, remove the test repository from the fine-grained token's access (or take away `Contents: read`). Refresh
  and preview again: write the sentence IdeaPot shows (**The source denied access** or **The source has no document at this
  address**) and **probe** the provider's status class for the same request. Restore the token's access afterwards.
- **G10** Preview a path outside the grant prefix (`outside/outside.md`): the fixed refusal for a path the topic does not
  allow, before any request.
- **G11** Preview a repository that is not in the connection's list: the same kind of fixed refusal.
- **G12** Rename the test repository, then preview and refresh the registered document: the host answers with a redirect and
  IdeaPot does not follow it (**The source sent a response that could not be read**). **probe** the status class. Compare
  the event types of section 6 query 1 before and after: nothing was recorded. Rename it back.
- **G13** Preview the symbolic link: observe the reason shown (the real answer's `type` for a link) and whether the member
  can keep it as unconfirmed.
- **G14** Preview the submodule path, the directory path and the LFS pointer file: one reason each.
- **G15** Preview the text file over 1 MiB: **The document exceeds the size limit**.
- **G16** Preview the `.rst` file: write the reason shown for a path whose extension is not Markdown or text.
- **G17** A redirect to a private address: the real host is not expected to redirect to one, so this is probably
  `not-applicable` (say why in the note). The refusal itself is covered by the adapter tests against the fake host; it is
  not part of this live check unless the real service does answer such a redirect.
- **G18** A rate limit or a transient host failure shown as its fixed reason (**The source asked to slow down** or **The
  source could not be reached or reported an error**): only if you meet one; otherwise `not-triggered`. Never try to
  exhaust a quota on purpose.

### Slack (connection `live-slack`)

- **S1** Preview and register **One thread** of the public channel by its link: the preview shows the channel name,
  **Source boundary: Public channel**, the counts and the speakers' display names; the material shows the scope as origin,
  the content digest as version and the boundary.
- **S2** Register **A time window** (UTC) of the public channel: only top-level messages are in it and a message with replies
  says how many replies were left out. Compare the first and last message of the window with the window you chose (the
  boundaries are inclusive).
- **S3** Register a thread of the **private** channel: **Private channel** as the boundary.
- **S4** **Refresh from source** with nothing changed: nothing changed.
- **S5** Edit a message, add a reply, then refresh: a newer version (registrant only); **Adopt this version** adopts it.
- **S6** Rename a speaker's display name, or the channel, then refresh: a newer version.
- **S7** Delete the first message of a thread that has replies, then refresh: observed as a newer version (the tombstone),
  not an access loss. Delete a reply and refresh: a newer version.
- **S8** Delete the first message of a thread that has **no** replies, then refresh: an **access loss** for the registrant.
- **S9** Remove the bot from the **public** channel (`/remove @bot`), refresh: an access loss. Re-invite it and refresh:
  restored. Do the same for the **private** channel. **probe** `conversations.info` for each state (the `error` code).
- **S10** Preview the **public channel the bot never joined** (granted to the topic): the refusal shown (**The source denied
  access** or **The source has no document at this address**). **probe** the same.
- **S11** The thread with the agreeing message and a reaction: register it and compare the list of event types before and
  after (section 6, query 1): only `Material…` types are added, no claim, stance, decision, alignment or objection. The page
  says an agreeing message is not team agreement.
- **S12** Read the preview and the stored text of S1, S2 and the notation messages for provider identifiers: no `<@…>`,
  `<#…>` or `<!…>` forms, no user, bot or team ids, no e-mail addresses, no reaction names.
- **S13** The notation messages are normalised: the mention, the channel link, the labelled link, `&amp;`/`&lt;`/`&gt;`,
  the emoji shortcode, the file share, the app message, the edit mark and the join message each read as the product's
  fixed text rules say, and nothing is cut.
- **S14** The cursor path: a thread or window that the real service answers in more than one page (`has_more`). The adapter
  asks for pages of at most 200 and the pilot budget allows 200 messages (`config/pilot/input-budget.json`,
  `conversation.max_messages`), so this usually stays `not-triggered`; if the service pages earlier, record what you saw.
- **S15** A rate limit (`ratelimited`, HTTP 429) or a transient failure shown as its fixed reason: only if you meet one;
  otherwise `not-triggered`. Never try to exhaust a quota on purpose.
- **S16** The five scopes are enough: every scenario above ran with exactly those scopes. If a call answered `missing_scope`,
  record **no** and the scope the provider named.
- **S17** Compare the permalink shown for a message with the link Slack's **Copy link** gives for the same message, by eye:
  same form or not (do not paste either).
- **S18** Preview a thread link or a window of a channel that is **not granted** to the topic (a channel you did not grant,
  or a link whose channel differs from the selected one): the fixed refusal before any request, with nothing recorded
  (section 6 query 1 before and after).

### Both services

- **B1** **Rotation.** Make a second valid token at the provider (GitHub: a second fine-grained token; Slack: whatever the
  app settings offer for a second valid bot token). Keep a copy of the old value first, then write the new one to a new
  file in the same directory and `mv` it over the old name ([connector-credentials.md](connector-credentials.md), Rotation),
  then `connectors check` (ready) and register or refresh again: it works with no restart. Per service (use the other
  secret file name for Slack):

  ```bash
  old=$HOME/.live-check-old; install -d -m 0700 "$old"
  install -m 0600 secrets/connectors/live-git-token "$old/live-git-token"
  read -rsp 'New GitHub test token: ' v; (umask 077; printf '%s' "$v" > secrets/connectors/live-git-token.new); unset v; echo
  mv secrets/connectors/live-git-token.new secrets/connectors/live-git-token
  ```

- **B2** **The old secret is refused.** Revoke the old token at the provider. **probe** the old token against the provider
  (section 5, with the file in `$old`): it is refused. Then put the old value back (`cp -p` of the file in `$old` over the
  secret name, keeping a copy of the new one in `$old` first), preview again: **The source denied access**. Do **B3** now,
  then restore the new token. If the provider kept the old value valid, record that as `no`.
- **B3** With the refused token in place (before B2's restore), **Register as unconfirmed**, then try to cite the material
  in a claim: it is recorded as unconfirmed, is not offered as evidence and the citation is refused.
- **B4** Preview a repository path through `live-unreachable` and a thread through `live-unreachable-slack`: **The source
  could not be reached or reported an error** each, and nothing is recorded (section 6 query 1 before and after).
- **B5** After B1 to B4, section 6: no secret and no provider identifier in logs and ledger.

## 5. Provider probes (read-only)

A probe asks the provider directly, from the pilot host, to learn its status class or error code for the same request. The
token is read from a file and sent as a header on standard input, so it is never on a command line; the output is a status
code or a Slack error code, never a body. The old token for B2 is the `0600` file you kept outside the checkout.

```bash
# GitHub: the status code of a contents read of the registered path (use the file of the token under test)
printf 'Authorization: Bearer %s\n' "$(cat secrets/connectors/live-git-token)" |
  curl -sS -o /dev/null -w '%{http_code}\n' -H @- -H 'Accept: application/vnd.github+json' \
    "https://api.github.com/repos/$repo/contents/docs/live-check.md?ref=$branch"
# GitHub: the status of the compare answer for a reviewed commit that is no longer on the branch (G7)
printf 'Authorization: Bearer %s\n' "$(cat secrets/connectors/live-git-token)" |
  curl -sS -o /dev/null -w '%{http_code}\n' -H @- "https://api.github.com/repos/$repo/compare/$old_sha...$branch"
printf 'Authorization: Bearer %s\n' "$(cat secrets/connectors/live-git-token)" |
  curl -sS -H @- "https://api.github.com/repos/$repo/compare/$old_sha...$branch" | jq -r '.status // "-"'

# Slack: only `ok` and the error code of conversations.info for a channel (S9, S10, B2); never print the body
printf 'Authorization: Bearer %s\n' "$(cat secrets/connectors/live-slack-bot-token)" |
  curl -sS -H @- --data-urlencode "channel=$channel" https://slack.com/api/conversations.info |
  jq -r '[.ok, (.error // "-")] | @tsv'
```

`$repo` is `<owner>/<test-repository>`, `$branch`, `$old_sha` and `$channel` are set in your shell by hand (`read -r`). Write
only the status class (`2xx`, `3xx`, `4xx`, `5xx`; the code itself is fine), the compare `status` word or the Slack `error`
word. Do not run the Slack or compare probes without the `jq` filter: a body carries ids and names. The probes' Slack and
GitHub requests are made with the token under test, so use the old-token file in `$old` for B2.

## 6. No secret and no provider identifier in logs and ledger

Run at the default log level (leave `RUST_LOG` unset; do not raise it for this check, README "Run the server with `RUST_LOG`
unset"). The commands only read, and print counts or event type names.

**L1. Logs hold no secret and no provider identifier.** Every secret file, the old token files and the identifier forms are
searched in the logs of every service; only counts print. The log copy is deleted when the subshell ends.

```bash
(
  umask 077; log=$(mktemp); trap 'rm -f "$log"' EXIT
  scripts/pilot-release.sh compose logs --no-color --no-log-prefix app daemon proxy > "$log"
  for f in secrets/connectors/* "$HOME"/.live-check-old/*; do printf '%s: ' "${f##*/}"; grep -c -F -f "$f" "$log"; done   # each 0
  grep -c -E 'xox[abeoprs]-|xapp-|gh[pousr]_|github_pat_|[Bb]earer ' "$log"                      # 0
  grep -c -E '<@[UWB][A-Z0-9]+|<#[CG][A-Z0-9]+|[UWBT][A-Z0-9]*[0-9][A-Z0-9]{6,}' "$log"          # 0
  # your channel ids, the repository name and the workspace host name, one at a time (they are not secrets)
  read -rp 'value (empty to stop): ' value
  while [ -n "$value" ]; do grep -c -F -e "$value" "$log"; read -rp 'value (empty to stop): ' value; done   # each 0
)
```

A hit is an observation to investigate, not something to paste: write the count and which pattern, never the log line.

**L2. The ledger holds no secret and no provider identifier.** `events` is the ledger table; its `payload` holds the
canonical event bytes. The queries read only and print counts and event type names:

```bash
scripts/pilot-release.sh compose exec -T postgres sh -c 'psql -tA -U "$POSTGRES_USER" -d "$POSTGRES_DB"' <<'SQL'
-- 1. event types, before and after a registration or refresh (run twice and compare)
SELECT event_type, count(*) FROM events GROUP BY event_type ORDER BY event_type;
-- 2. token prefixes in any event: expect 0
SELECT count(*) FROM events WHERE encode(payload, 'escape') ~ '(xox[abeoprs]-|xapp-|gh[pousr]_|github_pat_|Bearer )';
-- 3. Slack user, bot and team id shapes in any event: expect 0
SELECT count(*) FROM events WHERE encode(payload, 'escape') ~ '\y[UWBT][A-Z0-9]*[0-9][A-Z0-9]{6,}\y';
SQL
```

Run query 1 before and after every scenario that must record **nothing** (G12, S18, B4): the lists must be equal.

For each of your channel ids, the repository name and the workspace host name, ask which event types carry it (it prints
event type names and counts, never the value):

```bash
read -rp 'value: ' NEEDLE; export NEEDLE
scripts/pilot-release.sh compose exec -T -e NEEDLE postgres sh -c 'psql -tA -U "$POSTGRES_USER" -d "$POSTGRES_DB"' <<'SQL'
\set needle `printenv NEEDLE`
SELECT event_type, count(*) FROM events WHERE position(convert_to(:'needle', 'UTF8') IN payload) > 0 GROUP BY event_type ORDER BY event_type;
SQL
unset NEEDLE
```

The channel scope text and the repository name are stored as content (`topic_content`), not in events, so no rows is the
expected answer [INFERENCE: the design says events hold only references]. A row is an observation: record the event type name
(no value) in the differences table; the agent decides afterwards.

**L3. Stored text and pages hold no provider identifier.** Run this query (it prints a count), and look at the preview and
the stored text of S1, S2 and the notation messages (S12) and at the S-05 rows: display names only, no mention forms.

```bash
scripts/pilot-release.sh compose exec -T postgres sh -c 'psql -tA -U "$POSTGRES_USER" -d "$POSTGRES_DB"' <<'SQL'
SELECT count(*) FROM topic_content WHERE body ~ '<@[UWB][A-Z0-9]+|<#[CG][A-Z0-9]+|\y[UWBT][A-Z0-9]*[0-9][A-Z0-9]{6,}\y';
SQL
```

**L4. The CLI prints no secret and no identifier.** The output of `connectors check` and `admin connector-scope list` holds
only fixed lines and the grant rows you made.

## 7. After the run

1. Revoke both test tokens at the provider and delete the old-value directory (`rm -rf "$HOME/.live-check-old"`). Remove
   `secrets/connectors/live-*`, `secrets/live/connectors-live.json` and `secrets/docker-compose.live.yml`.
   `unset IDEAPOT_PILOT_EXTRA_COMPOSE_FILES`, then
   `scripts/pilot-release.sh compose up -d --no-deps --force-recreate app` so the pilot has no connector configured again
   ([pilot-operations.md](pilot-operations.md), Secrets: none exist in the pilot).
2. Revoke the connector scope grants of the synthetic topic if the topic stays (`cli admin connector-scope revoke` takes the
   arguments of `grant`). The synthetic topic, its grants and its registered and unconfirmed materials remain in the pilot's
   append-only ledger, content store and backups: that is why the check uses a synthetic topic.
3. `git status --porcelain` shows only the filled record; `bash scripts/check-connector-override.sh` exits 0.
4. Fill the record in [connector-credentials.md](connector-credentials.md) (`run-by` is set; `user-signed` is left for the
   user) and hand the differences table to the agent's follow-up. Deleting the test repository and channel is optional;
   keep them if the follow-up may need another live run.

## What happens next

- The record is complete and its pass rule holds, including the user's signature: ticket 11.14's live step is done. **11.14
  stays in progress** until every `differs = yes` row is turned into a fake-host fixture and an adapter test that make the
  adapter match the real service, and those tests pass. That fixture and adapter-test work follows the differences table.
- Then 11.12 (the refactor sweep, which follows 11.13) and, after it, 16.1 (the real pilot) are unblocked from the connector
  side.
