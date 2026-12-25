# Facilitator run sheet for tickets 16.2 and 16.4 (one session)

Prepared by an agent on 2026-12-25. It adds what the pack of 2026-12-16 lacks: the 16.4 items, the Korean session and the
facts that changed since. Where `session-guide.md` or `session-prep.md` differ from this sheet, this sheet wins. No
participant field is filled, no session date is set and no session stack is running.

## What you decide or bring

- Three real people, pseudonyms A, B, C. At least one reads Korean. Keep the person-to-pseudonym list outside the repository.
- A date and 90 minutes.
- That the written approval of 2026-12-16 still holds (`gpt-6-luna`, the synthetic and demo topics, purpose `demo`).
- In the 16.4 checklist copy the pseudonyms must read `P<n>`: **A = P1, B = P2, C = P3**.

## 1. Set up (the day before)

Use a separate worktree. The runbook's first block replaces the passwords and `CURSOR_KEY` in `.env`, so do not run it in
your working checkout.

```bash
cd /home/lunarpulse/dev_ws/IdeaPot
git worktree add --detach ~/ideapot-iu2-session HEAD
cp .env ~/ideapot-iu2-session/.env
cd ~/ideapot-iu2-session && (cd e2e && npm ci && npx playwright install chromium)
git rev-parse HEAD      # record it
```

Then follow `docs/internal-use.md` from "Prepare `.env`" to "Smoke", with these three changes:

```bash
export IU_PROJECT=ideapot-iu2
export IU_AI=on
export IU_APPROVED_BASE_URL=https://api.openai.com/v1
```

- Team accounts: run the `iu-dev` and `iu-research` lines. Also run the `iu-support` line (remove its `#`): it is the
  pre-check account and no participant gets it.
- Data processing approval: run the runbook's command. It records no D82 criteria, so Settings shows `승인 기준: 기준 기록 없음`.
  Add `--training-use-excluded`, `--abuse-log-retention-accepted` and `--subprocessors-reviewed-on <date>` only for what you
  have really confirmed.

Checked on 2026-12-25 at `506f9625`, on a throwaway project with AI off: the runbook blocks ran as written, the build took
9 minutes, both seeds, the accounts and the smoke (`1 passed`) worked. **Not checked:** anything that calls the model. The
pre-check in section 3 is the first real call.

## 2. How the participants reach the app

The stack runs inside the devcontainer (`683b33325431`). The host reaches it at the container's address, which was
`172.18.0.8` on 2026-12-25. Read the current one with `hostname -I` inside the container.

- On the host machine itself: `http://172.18.0.8:8080`.
- From other devices on your network, forward a host port. Run this **on the host** (not tested from here):

```bash
docker run -d --rm --name ideapot-iu2-forward --network host alpine/socat TCP-LISTEN:8080,fork,reuseaddr TCP:172.18.0.8:8080
```

Participants then open `http://<host LAN address>:8080`. It is plain HTTP: use only a trusted private network. Stop the
forwarder with `docker stop ideapot-iu2-forward` afterwards.

## 3. Pre-check (with `iu-support` only)

Each account has **one** private session per topic with 10 questions, and spent questions are not returned. Do not ask
anything with the accounts of A, B or C before the session.

As `iu-support`: switch to Korean, send one private question, see the progress sentences and a Korean answer, and see
`설정` → `자동화 한도` show 10.

## 4. The session is in Korean

Each participant presses `한국어로 보기` on the sign-in screen **before** the first AI request. The AI writes in the language
the screen had when the request started, and earlier answers are not translated. (The button is also at the bottom of the
left navigation.)

These stay English on a Korean screen. They are known limits, not `answer-locale` failures: the item sentences inside
`현재 맥락` (for example `… — Uncertainty`, `… disputes … — unresolved`, the access-limit sentence), the `다음 행동` list, and
the state words on a claim card (`Conditional assumption · Claim`).

## 5. The question limit

Every model call spends one of the 10: a question, a summary, a breadth check, a wording suggestion, a claim draft, an
order suggestion, and each step of an automatic run. One answered automatic question can spend up to 3. Expect a
participant to run out. Write down who did and at which step: 16.3 needs it.

Raising a limit is optional. Find the session, then raise it:

```bash
dc exec -T postgres psql -U ideapot -d ideapot -c "select session_id, owner_id, question_limit, questions_used from ai_session_projection"
iu demo-seed /app/cli admin session-limit --session <session_id> --limit <current+2> --actor-id "$IU_OWNER_ID"
```

The person who asked then presses `세션 재개` and starts the automatic questions again.

## 6. The two items of 16.4

Do them after the participant steps of `session-guide.md`. Only the person answers. Do not suggest an answer.

**Korean sentence meaning** (the person who reads Korean). They read the AI sentences on their own screen: an answer, an
automatic question with `질문한 이유`, and a claim draft. Ask: "방금 읽은 AI 문장이 무슨 뜻이었나요? 본인 말로 말해 주세요. 이해하지
못한 문장이 있었나요?" The outcome is `passed` only when they say the meaning was right and give their pseudonym.

**SM-C2, the affected person** (for example B). The position must be their own; skip the item if they have none.

1. A, on `근거와 주장`: `주장 기록` with a synthetic sentence, `기여 형태` `주장`, `검증 상태` `조건부 가정`, a `확인 조건`, then
   `주장 기록하기`.
2. B, on the same screen, at that claim: `반론 제기하기`, write their own `이유`, then `반론 제기`.
3. B opens `개요` → `현재 맥락` → `이견과 한계`. The line reads `iu-dev의 이의: “<claim>” — 검토 중`, and `주장 보기` leads to
   the claim with the reason.
4. Ask B: "당신이 제기한 이견이 이 요약에 남아 있나요?" `passed` only when B says so and gives their pseudonym.

An agent walked these steps on the throwaway stack in Korean on 2026-12-25 and the line appeared. That shows the screen
works. It is not anybody's confirmation.

## 7. The checklist copy for 16.4

```bash
awk '/^## Real-model checklist/{f=1;print;next} f&&/^## /{exit} f' docs/pilot-evaluation.md > ~/ideapot-records/16.4-real-model-checklist.md
```

- Fill `run-date`, `model` `gpt-6-luna`, `locale` `ko`, `backend` `postgres`, `case-kind` `synthetic`, `run-by`.
- The two person items take the person's outcome and `confirmed-by` (`P1`, `P2` or `P3`). Without an answer: `not checked`
  and `none`.
- The other eight items are what the operator really saw in this Korean session, else `not run` or `not checked`. Each
  `note` is a screen name only.
- You write `user-signed` yourself. Then: `scripts/check-pilot-evaluation.sh --filled ~/ideapot-records/16.4-real-model-checklist.md`
  must exit 0.

The path is inside the devcontainer.

## 8. Close

1. Collect the confirmation sheets, write the Notes entry from `record-template.md`, delete the copies.
2. Stop the forwarder. Clean up as `docs/internal-use.md` says (`docker compose -p ideapot-iu2 --profile demo down -v`),
   then `git worktree remove --force ~/ideapot-iu2-session`.
3. 16.2 is done when the Notes entry holds each participant's SM-C1 answers. 16.4 is done when both person items hold the
   person's answer and the signed copy passes the checker. An item left `not checked` keeps 16.4 open.
4. If anyone answers `늘었다`, or D3-3 `있다`, decide what it means before the ticket is closed.
