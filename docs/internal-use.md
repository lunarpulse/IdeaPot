# Internal use session runbook (isolated Compose project)

This runbook stands up a disposable session stack for an **internal-use session on a synthetic topic**
(epic experience-conformance entry 14; the second session reuses it as-is). Projects it uses:

| Project name | Purpose |
| --- | --- |
| `ideapot-iu1` | the live session stack |
| `ideapot-iu1-dry` | the preparation dry run (thrown away) |
| `ideapot-iu1-turso` | optional: the Turso backend variant (see [Turso option](#turso-option)) |

Every command below carries `-p "$IU_PROJECT"` (directly or through the `dc` helper) so that the session stack's volumes (`pgdata`, `blobs`) belong
to its own project. The default project's `docker compose --profile e2e down -v` (used by
`e2e/compose-e2e.sh` and narrow scripts) cannot delete them, and the session's `down -v` cannot touch other stacks.

Synthetic content only: no real team material and no personal data in the fixture or in anything participants
type, **including questions sent to the AI** (they leave for the external model provider). Plain HTTP on a trusted
private network: passwords and session cookies cross it in plaintext (D62); never reuse a real password.
The approval described below is for these synthetic topics only.

Run every command from the repository root, in one bash shell, in the order of this document.

## Prerequisites

- A Docker host on a trusted private network; a checkout at the revision to be tested (`git rev-parse HEAD`);
  `jq`, `openssl`, and Node.js with `e2e/` dependencies (`cd e2e && npm ci && npx playwright install chromium`) on the machine that runs the smoke.
- Free host ports **8080** (the production `app`) and **127.0.0.1:5432** (the `postgres` service of *every*
  Compose project in this repository publishes it; two stacks cannot run at once, and neither can the e2e gate next to a session stack).
  Check before starting: `docker ps --format '{{.Names}} {{.Ports}}'` and `lsof -iTCP -sTCP:LISTEN -P -n | grep -E ':(8080|5432)\b'`.
  Other helper containers on other ports are unaffected. Do not change `docker-compose.yml` to work around a conflict.
- **Keep the session stack alone on the host.** Do not run `e2e/compose-e2e.sh`, `/tmp/ideapot-e2e-narrow.sh` or any other gate while it is up: they use the same ports and load the host.

## Prepare `.env` (uncommitted; starts nothing)

Copy `.env.example` to `.env` if it does not exist, then make sure these entries are set (names only; values are never written in this repository):

- `POSTGRES_PASSWORD`, `CURSOR_KEY`, `COOKIE_SECURE=false`.
- `DEMO_ACCOUNT_PASSWORD`, `DEMO_JIMIN_PASSWORD`, `DEMO_JUNHO_PASSWORD`, `DEMO_MINSEO_PASSWORD` — the demo accounts that the presentation tour uses.
- `OPENAI_API_KEY`, `OPENAI_MODEL=gpt-6-luna`, `OPENAI_BASE_URL` (unset or the direct OpenAI endpoint; see Step 0), `IDEAPOT_QUESTION_LIMIT`, `IDEAPOT_CONTEXT_INPUT_BUDGET`.
- `OTEL_EXPORTER_OTLP_ENDPOINT` stays **empty** and the `observability` profile is not used: no hidden behaviour collection.
- `IU1_OWNER_PASSWORD`, `IU1_OPERATOR_PASSWORD`, and one `IU1_P_<ROLE>_PASSWORD` per team role account (`IU1_P_DEV_PASSWORD`, `IU1_P_RESEARCH_PASSWORD`, …).

**Replace every checked-in placeholder with a unique session-only value — not only the `IU1_*` ones.** The stack answers on the LAN, so `.env.example`'s `replace-with-…` strings
(`POSTGRES_PASSWORD`, `DEMO_ACCOUNT_PASSWORD`, the three `DEMO_*_PASSWORD`s) and an empty `CURSOR_KEY` must not survive. Generate fresh values for this session (never reuse a value from an earlier demo or a real password),
and hand each person only their own, separately. Keep the handle-to-person mapping out of the repository. One function, `iu_env_names`, holds the list; the loop below writes exactly those names and the check reads exactly the same names. (It is a function, not a variable, because a variable could be overwritten by whatever `.env` defines when it is sourced.)

```bash
[ -f .env ] || cp .env.example .env
iu_env_names() { echo POSTGRES_PASSWORD DEMO_ACCOUNT_PASSWORD DEMO_JIMIN_PASSWORD DEMO_JUNHO_PASSWORD DEMO_MINSEO_PASSWORD CURSOR_KEY \
  IU1_OWNER_PASSWORD IU1_OPERATOR_PASSWORD IU1_P_DEV_PASSWORD IU1_P_RESEARCH_PASSWORD IU1_P_SUPPORT_PASSWORD IU1_P_DESIGN_PASSWORD; }
setenv() {   # setenv <NAME> <value>: replace the line or append it; the value is never printed
  if grep -q "^${1}=" .env; then sed -i "s|^${1}=.*|${1}=${2}|" .env; else printf '%s=%s\n' "$1" "$2" >> .env; fi
}
for name in $(iu_env_names); do
  if [ "$name" = CURSOR_KEY ]; then setenv "$name" "$(openssl rand -hex 32)"; else setenv "$name" "$(openssl rand -base64 18 | tr -d '/+=')"; fi
done
iu_check_env() {   # stop on a missing, empty or placeholder value; prints names only, never values
  local bad=0 name value
  [ -n "$(iu_env_names)" ] || { echo "STOP: the name list is empty" >&2; return 1; }
  [ -f .env ] || { echo "STOP: .env is missing" >&2; return 1; }
  for name in $(iu_env_names); do
    value="$(grep -m1 "^${name}=" .env | cut -d= -f2-)"
    case "$value" in ''|replace-with-*) echo "STOP: $name is missing, empty or a placeholder" >&2; bad=1 ;; esac
  done
  return $bad
}
iu_check_env && echo ".env ok"
```

Rerunning the loop rotates every value (and any person who already got a password needs the new one). A project's PostgreSQL volume keeps the password it was first created with:
a changed `POSTGRES_PASSWORD` needs a new project name or `down -v` first. The `TRACER_*` and `IDEAPOT_E2E_S3_*` values belong to the e2e profiles; the session stack does not start those services.
`demo-seed` only passes the variables its service definition lists into the container; pass the session variables with `-e` as shown below.

## Step 0: decide the AI branch before anything starts

The seeds below record data processing approvals themselves (the demo fixture approves the demo topic, the synthetic fixture approves the synthetic topic), and the server
sends a private question to the model whenever it holds a key *and* an approval for that topic. So **skipping the final `approve` command does not switch AI off**. The only switch is the key the app receives.
Decide the branch now, before `build`/`up`/seed. With no model the app cannot open a private AI session at all (`open_topic_ai_session` refuses it), and the private-insight form is offered only inside an open session,
so in Branch B there is also no insight authoring or sharing.

**Branch A — AI on.** Only with the user's **written data processing approval** in hand: OpenAI `gpt-6-luna`, purpose `demo`, both synthetic topics (synthetic + demo),
response storage off, no hosted tools, and the D82 minimum criteria confirmed (no training use, abuse-monitoring log retention of 30 days, sub-processors checked), recorded with its date in section 0 of the session record.
Disabling response storage does not mean zero provider retention; the session does not use Zero Data Retention. The adapter posts the key and every prompt to whatever `OPENAI_BASE_URL` says (`crates/adapters/src/llm.rs`),
so the endpoint is checked, from a value copied out of the approval, every time a compose command runs.

**Branch B — AI not used** (no written approval yet, no key, or the user decided against; the default). The helper below exports an **explicitly empty** key *after* loading `.env` and stops if the shell value is not exactly empty,
so a real key in `.env` never reaches Compose. Record "AI not used" in section 0 of the session record. **Branch B instruction, the same everywhere: show the private AI panel only — no questions, no insight authoring, no sharing** (the presentation tour, S3 of the session guide, and the AI step of the dry-run walk are all skipped except for showing the panel).
Never run the `approve` command in this branch. The seed-generated approval records exist in the ledger but cannot be used without a key.

Define the project, the branch and the helpers once per shell, **after** `.env` has been sourced (the block sources it first and sets the decision afterwards, so `.env` cannot override it). **Every** compose command after this point goes through `dc` (or `iu` for one-off seed containers).
`dc` refuses to run unless `iu_check_env` passes, and it re-sources `.env` on every call, then **restores** `IU_PROJECT`, `IU_AI` and `IU_APPROVED_BASE_URL` to the values the shell held before the call, so neither a changed `.env` nor a failed check can start an AI-enabled app by accident
(in a fresh shell without these definitions `dc` simply does not exist and nothing starts):

```bash
set -a; . ./.env; _src=$?; set +a                                       # source FIRST (a failed source is reported and every dc call fails the same way)
[ "$_src" -eq 0 ] || echo "STOP: .env could not be sourced" >&2
export IU_PROJECT=ideapot-iu1     # set AFTER the source; dry run: ideapot-iu1-dry; standalone demo: ideapot-demo
export IU_AI=off                  # the Step 0 decision: off = Branch B (default), on = Branch A
unset IU_APPROVED_BASE_URL        # never inherit approval from .env or an earlier session
# Branch A only: copy the endpoint from the written approval (not from .env), e.g.
# export IU_APPROVED_BASE_URL=https://api.openai.com/v1
iu_env() {   # snapshot the decision, load .env, restore the decision, then apply the branch; never prints a secret
  local ai="${IU_AI:-off}" project="${IU_PROJECT:-}" approved="${IU_APPROVED_BASE_URL:-}" src
  set -a; . ./.env; src=$?; set +a
  IU_AI="$ai"; IU_PROJECT="$project"; IU_APPROVED_BASE_URL="$approved"      # .env cannot change the decision
  [ "$src" -eq 0 ] || { echo "STOP: .env could not be sourced" >&2; return 1; }
  [ -n "$IU_PROJECT" ] || { echo "STOP: IU_PROJECT is empty" >&2; return 1; }
  if [ "$IU_AI" = on ]; then
    [ "$IU_APPROVED_BASE_URL" = https://api.openai.com/v1 ] || { echo "STOP: Branch A needs the direct OpenAI endpoint from the written approval" >&2; return 1; }
    [ "${OPENAI_BASE_URL:-https://api.openai.com/v1}" = "$IU_APPROVED_BASE_URL" ] || { echo "STOP: OPENAI_BASE_URL differs from the approved endpoint" >&2; return 1; }
    [ "${OPENAI_MODEL:-gpt-6-luna}" = gpt-6-luna ] || { echo "STOP: OPENAI_MODEL is not gpt-6-luna" >&2; return 1; }
    [ -n "${OPENAI_API_KEY:-}" ] || { echo "STOP: Branch A needs OPENAI_API_KEY in .env" >&2; return 1; }
  else
    export OPENAI_API_KEY=
    [ "${OPENAI_API_KEY+set}" = set ] && [ -z "$OPENAI_API_KEY" ] || { echo "STOP: OPENAI_API_KEY is not exactly empty" >&2; return 1; }
  fi
}
dc() { iu_check_env && iu_env && docker compose -p "$IU_PROJECT" "$@"; }       # every compose command; a failed check blocks it
iu() { dc --profile demo run --rm "$@"; }                                       # one-off demo-seed container
```

**Preflight (before anything is built or started).** `docker compose config` is a preflight only; it shows what Compose *would* pass, not what a running container holds. Branch B must print `key_length=0`; Branch A must print the approved endpoint, `gpt-6-luna` and a non-zero length. **STOP** on anything else.

```bash
dc config --format json | jq -r '.services.app.environment | "base_url=\(.OPENAI_BASE_URL) model=\(.OPENAI_MODEL) key_length=\(.OPENAI_API_KEY | length)"'
```

Moving from Branch B to A later is a pre-session step (written approval first, then `IU_AI=on` and the preflight, then `dc up -d app daemon` and the running-container check below); never during a session.

## Start the stack

```bash
dc --profile demo build app daemon demo-seed   # one compile, shared by the three services
dc up -d app daemon
dc ps                                          # app and daemon Up, postgres healthy
```

The build compiles the release server inside Docker (one compile was recorded at 425 seconds in the dry run; plan for several minutes). `docker compose run demo-seed` builds its own image when it is missing, so
build it together with `app` and `daemon` as above. **Do not edit the checkout between the build and the seed**: `.dockerignore` excludes `demo/` and `_bmad-output/` but not
the README, `docs/` or any other tracked file, and a change to any file in the build context invalidates the compile layer, so the next build compiles again.
Separately, never edit `demo/` after seeding (see Seed).

**Running-container check (what the app really holds; never prints the key).** Branch B must show `key_length=0`; Branch A must show the approved endpoint, `gpt-6-luna` and a non-zero length. **STOP** otherwise.

```bash
dc exec -T app sh -c 'echo "base_url=${OPENAI_BASE_URL} model=${OPENAI_MODEL} key_length=${#OPENAI_API_KEY}"'
```

Check that the app answers from the machine the participants will use (the LAN address is what participants use; on a host where the checkout runs inside a devcontainer, use the address that container can reach):

```bash
read -r -p 'Host LAN address the participants use: ' IU_HOST
curl -fsS -o /dev/null "http://${IU_HOST}:8080/login" && echo "app answers"
```

## Seed

1. **Demo topic** (the presentation tour uses it; it also records the demo approval):
   ```bash
   iu demo-seed > /tmp/iu1-demo-seed.json
   DEMO_TOPIC="$(jq -r '.topics[] | select(.key == "demo-pilot-onboarding-v1") | .topic_id' /tmp/iu1-demo-seed.json)"
   ```
   The container runs `migrate` and then the demo seed; its stdout is the seed JSON (progress goes to stderr). A rerun is idempotent and prints the same JSON.
2. **Synthetic topic** — twice; the two outputs must be byte-identical:
   ```bash
   iu -e IU1_OWNER_PASSWORD -e IU1_OPERATOR_PASSWORD demo-seed /app/cli seed \
     --fixture /demo/internal-use-1/fixture.json --json > /tmp/iu1-seed.json
   iu -e IU1_OWNER_PASSWORD -e IU1_OPERATOR_PASSWORD demo-seed /app/cli seed \
     --fixture /demo/internal-use-1/fixture.json --json > /tmp/iu1-seed-2.json
   cmp /tmp/iu1-seed.json /tmp/iu1-seed-2.json && echo identical
   IU_TOPIC="$(jq -r '.topics[0].topic_id' /tmp/iu1-seed.json)"
   IU_OWNER_ID="$(jq -r '.people[] | select(.handle == "iu-owner") | .account_id' /tmp/iu1-seed.json)"
   IU_OPERATOR_ID="$(jq -r '.people[] | select(.handle == "iu-operator") | .account_id' /tmp/iu1-seed.json)"
   ```
   Expected shape: schema 4, 2 accounts, 1 topic with 3 materials (**1단계 계획 초안**, **가상 고객 인터뷰 요약**, and the `Only me` **내부 비용 추정 메모**), and an approval for the synthetic topic only.
   The seed leaves `iu-owner` as the only member. It does **not** change the password of an account that already exists; use `admin account reset` for that.

Do **not** edit `demo/fixture.json`, `demo/materials/*` or `demo/internal-use-1/*` after seeding: a changed seed body changes the stable command id and the rerun is refused.
`demo/internal-use-1/materials/customer-interviews-v2.md` is intentionally not seeded; `iu-owner` uploads it live as a new version.

## Team accounts

Create one account per participant role, admit it to the synthetic topic, then relate it with a one-line role reason. Order matters: an
account must exist before `admit`, and a related member must already be a member. The actor is the topic owner.

```bash
role() {  # role <handle> <PASSWORD_ENV_NAME> "<reason>"
  iu -e "$2" demo-seed /app/cli admin account create --handle "$1" --password-env "$2"
  iu demo-seed /app/cli admin topic-member admit  --topic "$IU_TOPIC" --member-handle "$1" --actor-id "$IU_OWNER_ID"
  iu demo-seed /app/cli admin topic-member relate --topic "$IU_TOPIC" --member-handle "$1" --actor-id "$IU_OWNER_ID" --reason "$3"
}
role iu-dev      IU1_P_DEV_PASSWORD      "배송 개발 역할 — 1단계 구현 범위 판단"
role iu-research IU1_P_RESEARCH_PASSWORD "고객 조사 역할 — 인터뷰 근거와 변화 판단"
role iu-support  IU1_P_SUPPORT_PASSWORD  "고객 지원 역할 — 알림 빈도 부담 판단"   # 4 participants
role iu-design   IU1_P_DESIGN_PASSWORD   "문구·화면 역할 — 알림 문구와 화면 판단"   # 5 participants (optional)
```

Three participants use `iu-owner`, `iu-dev`, `iu-research`; four add `iu-support`; five add `iu-design`. Create only as many accounts as there are people.
`iu-operator` is **not** a member of any topic: the operator account approves data processing and must see neither topic on its home.
An error `member account not found` means the `account create` step failed or was skipped.

## Data processing approval (Branch A only)

The server only checks `approval.permits("openai", OPENAI_MODEL, "demo", topic)` for each topic. The approval therefore has to name provider `openai`, model `gpt-6-luna`
(equal to `OPENAI_MODEL`), purpose `demo`, response storage off, no hosted tools. The approver is the operator's account (`iu-operator`).

**Per-topic keys.** An approval belongs to one key `(topic, provider, purpose)`. A new approval of a key replaces that key's settings as a whole; other topics keep theirs, so the synthetic seed's approval and the demo seed's approval do not displace each other. In Branch A finish with one approval naming **both** topics if either is missing or was approved with another model (the guard makes the line a no-op in Branch B):

```bash
[ "$IU_AI" = on ] && iu demo-seed /app/cli admin data-processing approve \
  --approver-id "$IU_OPERATOR_ID" --provider openai --model gpt-6-luna --purpose demo \
  --topic-id "$IU_TOPIC" --topic-id "$DEMO_TOPIC"
```

Replaying an **unchanged** fixture is idempotent (the approval command id is derived from its content, the existing receipt returns and no new event is written). A *fresh* approval (the first run of a fixture, a fixture whose approval content changed, or another explicit `approve` run) records a new decision for the topics it names and raises their key versions. `admin data-processing revoke` withdraws a key; nothing is sent for it until it is approved again. The user's written approval, and the endpoint checks above, come before the first run of this command on the live stack.

## Smoke

The browser-only smoke reads `demo/fixture.json` and signs in as the demo owner. Run it from the machine that has Node.js. Playwright loads every spec module named by `e2e/playwright.config.ts` before it
filters by file name, and those modules throw at load when `IDEAPOT_CLI` or the three `TRACER_*` account variables are unset (the README sentence that no CLI or tracer variable is needed is out of date).
The smoke itself uses none of them: the block loads `.env` through `iu_env` (it holds the demo owner's password), points `IDEAPOT_CLI` at any executable, and **explicitly supplies the three `TRACER_*` values as smoke-only placeholders** when `.env` does not define them (never real passwords; the loop writes `NAME=value` through a variable so no password literal appears in this document). `IU_HOST` is the address from the start check:

```bash
iu_check_env && iu_env && [ -n "${IU_HOST:-}" ] && ( cd e2e \
  && for v in TRACER_OWNER_PASSWORD TRACER_OBSERVER_PASSWORD TRACER_CONSULTANT_PASSWORD; do export "$v=${!v:-smoke-only}"; done \
  && IDEAPOT_CLI=/bin/true PLAYWRIGHT_BASE_URL="http://${IU_HOST}:8080" \
     npx playwright test e2e/smoke.spec.ts --reporter=list --output=/tmp/iu1-pw-out )     # 1 passed
```

`--reporter=list --output=…` keep the run from writing `e2e/test-results/` (a Compose run leaves that directory root-owned, and the experience reporter would try to rewrite it).

Then check once on the facilitator's screen: sign in as `iu-owner`, open **배송 알림 개편 1단계 범위 (합성 사안)** and walk S0–S1 of the session guide.
Sign in as `iu-operator` and confirm the home shows **neither** topic.

## During the session

- No code change, hotfix, redeploy or image rebuild. Defects are recorded, not fixed.
- No e2e gate, no narrow script, no other Compose project that publishes 5432 or 8080.
- No screen recording and no keystroke logging; OTLP export stays off; server logs and the ledger are never used to evaluate a person.
- **Stop (boundary violation, L1):** if anyone sees another person's private session, `Only me` material content or title, or an unshared insight:
  `docker compose -p "$IU_PROJECT" stop app` — keep the volumes (they are the diagnostic evidence; no `down -v`), record the time and kind, and ask the user.
- Defect classes B/M/L, and the stop rules L1–L4, are in the session guide.

## Clean up

These commands name the project explicitly and need no `.env` checks, so they work from any shell that has `IU_PROJECT` set.

### Mandatory disposal after real data was typed (L2)

If a participant typed real team content or personal data (L2) the stack **must be discarded** once the session record exists, **even if the user elected to retain the stack** and regardless of the
optional rules below: the data may also have gone to the external model. Record only the time and kind of the incident (never the content) and that it reached the AI, if it did, then run the commands below.
The one exception that delays disposal is L1 evidence (below).

### L1 evidence

After an L1 stop the volumes stay as diagnostic evidence until the user decides what to do with them. If the same session also had an L2 incident, the L2 disposal still applies as soon as the user has decided about the L1 evidence.

### Optional cleanup (the default after a normal session)

Copy the session record out of the volume's reach first. Then, only after the participants have confirmed their lines and the user decided to discard the stack:

```bash
docker compose -p "$IU_PROJECT" --profile demo down -v
docker compose -p "$IU_PROJECT" ps -a                 # empty
docker volume ls | grep "$IU_PROJECT"                  # no line
rm -f /tmp/iu1-*.json /tmp/iu1-*.err /tmp/iu1-*.env      # seed outputs hold account ids; any password file holds session passwords
```

Also delete participants' personal copies of the record form, restore `.env` to non-session values or remove the session-only values from it, and remove the images of the project if the disk is needed
(`docker image rm "$IU_PROJECT-app" "$IU_PROJECT-daemon" "$IU_PROJECT-demo-seed"`). If the user keeps the stack for a second session instead (no L2), the volumes stay and nothing above is run.

## Turso option

The production `app` of the Compose file uses PostgreSQL only. The Turso variant runs the same image under its own project and the same volumes for the database file:
`dc` with `IU_PROJECT=ideapot-iu1-turso` and `run -d --service-ports -e IDEAPOT_BACKEND=turso -e IDEAPOT_TURSO_DB_PATH=/blobs/iu1.db app`, with the seed and admin commands passed the same two variables and the same `blobs` volume
(see the README "Native Turso dev backend": same pair, same blob directory, `RUST_LOG` empty). Use it only after a dry run has passed the whole script on Turso; otherwise run on PostgreSQL. The first dry run (2026-11-21) did **not** exercise this path: the session runs on PostgreSQL.

## Dry run record

`_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/internal-use-1/dry-run-<date>.md` shows the commands of this runbook as executed, with exit codes and results.
The 2026-11-21 dry run predates Step 0, the helpers and the placeholder-replacement loop: it used the `.env` of the workstation (checked-in placeholders for the PostgreSQL and demo passwords) and sent two synthetic questions with the real key on the throwaway dry stack only
(see the report); a live run follows this document from the top.
