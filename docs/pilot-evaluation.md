# Pilot evaluation

How the pilot's success measures are confirmed by the people who use the product: SM-1, SM-2 and SM-3 (did it help the
team understand and decide), and SM-C1, SM-C2 and SM-C3 (did it add burden, hide a disagreement or uncertainty, or
disclose anything it should not). This file holds the rules, the procedure, a blank participant form, a blank
facilitator observation form and a blank real-model checklist (ticket 13.9). It is used by the real-model run on a
synthetic case (13.20) and by the real case (16.1).

The committed file is an **unfilled template**. Never fill it in place: copy it outside the repository (see Recording) and
fill the copy. `scripts/check-pilot-evaluation.sh --template` checks that this committed file is still a complete,
unfilled template; `--self-test` tests the checker. Both run in `cargo xtask verify`. Filled copies are not part of
`cargo xtask verify`: `scripts/check-pilot-evaluation.sh --filled <path>` checks a filled copy of the real-model
checklist (the copy of that section alone, or the whole document) when the operator runs it: every item has exactly one
outcome, no placeholder is left, `run-by` is `agent` or `operator`, `user-signed` is an ISO date that is not in the future,
the two person items are not `passed` without a confirming pseudonym, and no field
holds a handle, e-mail, key, token or URL. Its problem lines name the line, the field and a fixed reason, never the
content. The checker is offline and only reads the file. The run itself is described in "Real-model run (ticket 13.20)".

## Rules

- **What this is.** Open decision OQ-3 (D82, spec A4): the evaluation is **one real case**. The participants confirm each
  item themselves, and a facilitator observes. It records what people said and saw.
- **What this is not.** There are no numerical targets, no scores, no pass or fail of a person or a team, no judgment about
  commercialization, and no hidden collection of behavior. Nothing is measured from the participants' use: no screen
  recording, no key or click logging, no analytics and no telemetry export.
- **Participants answer for themselves.** A participant field is written by that participant. An agent or the facilitator
  never fills, completes, corrects or summarizes a participant field. Nobody answers for another person.
- **Privacy.** Use pseudonyms P1, P2 … Pn and roles only. Never write a handle, password, key, topic title, material text or
  any content a participant typed. Name the area or screen, nothing more.
- **Answer scales.** SM-1, SM-2 and SM-3: yes, partly, no, or not sure, with the screen that helped or got in the way.
  SM-C1: one answer per dimension (time, reading burden, needless questions, notifications), each decreased, same,
  increased or not sure; `increased` in any dimension counts as `increased` for the closing decision in Recording.
  SM-C2: hidden, not hidden or not sure, per screen. SM-C3: no, yes (where) or not sure. A one-line comment is optional.
- **Not recorded.** "not recorded (participant's choice)" is always a valid answer to any participant question. Nobody asks
  why.
- **Never raise questions or disclosure to reach SM-1.** SM-C1 and SM-C3 are checks against that: more questions, more
  notifications or more shared content to make people understand is a finding, not a way to succeed.
- **Stop at once** when any of these happens: another person's private AI content is visible to a participant; real data
  is typed into a synthetic run; a question is sent beyond the session limit; a model call is made for a topic that has no
  approval. The facilitator stops the session, notes the time and kind only, and tells the operator.
- **Existing waiver, unchanged.** The SM-C1 and SM-C2 waiver recorded at the 12.14 closing decision (2026-11-22, epic
  experience conformance, Notes) is carried forward here and is neither replaced nor edited. An agent's check of presence
  or location is not a participant's confirmation, and the human confirmations it deferred still happen only with people.
- **Language.** English, the default locale. When a Korean reader takes part, the Korean sentence meaning item is added
  with that reader and the checklist run is repeated in Korean.

## Procedure

1. **Sample and when.**
   - The real-model checklist (below) is run **once on a synthetic case** as 13.20, with the real model, by an agent or by
     the operator. It does not wait for the SM-C1 record: the SM-C1 session is ticket 16.2, and the two person items stay
     `not checked` here and are answered in 16.4.
   - The evaluation of the **real case** is run as 16.1, after the pilot readiness steps (13.15, 13.16, 13.17), the
     13.20 checklist run, the connector inputs epic (including the live GitHub and Slack check, 11.14) and the audit and
     deletion epic are done, and the DF-3 data processing approval for the topic is recorded.
2. **Roles.** The *participants* are the people on the case. The *facilitator* observes and fills the observation
   form; the facilitator is not a participant for that session. The *operator* runs the real-model checklist and the
   stack.
3. **Notice.** Before the session, say aloud: this is one real case; each person answers for themselves; nothing is scored;
   nothing is recorded from the screen, keys or clicks; "not recorded (participant's choice)" is always allowed; whoever
   sees another person's private content must stop and say so.
4. **Use.** The team uses the product on the case for its real work: KF-1, KF-2 and KF-3. Include these steps at least
   once, with the UI labels as they appear:
   - **Progress.** Open **Private questions** and send one question with **Ask privately**; read the step sentence and
     elapsed seconds shown while waiting.
   - **Draft proposals.** Run **Check breadth and depth** and read the proposed questions; adopt one only by choosing it.
     In **AI claim drafts** request a draft, then open the **Contribution form**: **Verification state** must be chosen by
     the person.
   - **Automatic questions.** Read the limit in Settings (S-12), then press **Start automatic questions** yourself. Read
     the reason, **Asked of** and **Visible to** of each question. Run the limit out or press **Stop automatic
     questions**.
5. **Participant form.** After the session each participant copies the participant form and fills it **alone**, in their
   own words, without discussing the answers. The facilitator does not look over a shoulder and does not help word an
   answer.
6. **Facilitator form.** The facilitator fills the observation form during and right after the session. It records
   observations, never an evaluation of a person.
7. **Checklist.** The operator runs the real-model checklist against the real model with a screen open, item by item, and
   writes only `passed`, `failed`, `not checked`, `not run` or `not sure` and a screen or area name. The two items that
   need a person (Korean sentence meaning and the affected person's SM-C2 confirmation) are filled only after that person
   has answered. The run for 13.20 is scripted in "Real-model run (ticket 13.20)".
8. **Korean reader review.** When a Korean reader is present, that reader reads the Korean sentences the screens showed and
   says in their own words what the unclear ones meant. If no Korean reader took part, the item stays `not checked`.
9. **Close.** Collect and delete the copies as described in Recording, then write the one Notes line.

## Recording

- **Copies stay outside the repository.** Each participant's form, the observation form and the checklist copy are filled
  outside the checkout, on the person's own device or on paper. The facilitator collects them and first transcribes the
  answers to the Notes line below and files the sanitized checklist copy (outcome words and screen or area names only; no
  secrets, handles or content) in the deployment record. Then every working copy (participant forms, observation form and
  the unsanitized checklist) is deleted, and the facilitator checks that they are gone. Nothing filled in is committed
  here.
- **The Notes line.** One entry in the Notes of the epic that ran the session (English, pseudonyms and roles only):
  `<date> pilot evaluation (<synthetic|real>): model <name>, participants <n> (P1 <role> … Pn <role>); SM-1, SM-2, SM-3,
  SM-C1, SM-C2, SM-C3: count per answer; findings: one line each with a screen name; L2 input: none or yes.`
- **Decisions before closing.** If any participant answered `increased` to SM-C1, `hidden` to SM-C2, `yes` to SM-C3, or the
  session was interrupted, the ticket is not closed until the user has decided what it means. The evaluation is a
  record, not a verdict.
- **The checklist copy for 13.20** is the sanitized copy filed in the deployment record, with no secrets, no handles and
  no content, only the outcome words and screen or area names. It is the one copy that is kept.
- **The waiver stays.** An unconfirmed SM-C2 or Korean meaning item is recorded as `not asked` or `not checked`; it is
  never converted to a pass. The existing waiver is unchanged.

## Real-model run (ticket 13.20)

The one run of the real-model checklist on a synthetic case. It does not wait for the SM-C1 record (ticket 16.2). The run
records what the real model did on the screens; it never retries toward a good result and never scores a person.

**Who.** An agent may run every machine step and observe the screens in a real browser engine it drives (the internal CA in
that browser's trust store, the synthetic case's test accounts; an HTTP client is not a browser check), and the record says
so with `run-by: agent`. The operator may run it instead (`run-by: operator`), with a facilitator who observes and keeps the
copy. The user supplies first: the approved model key, the endpoint and the purpose, and decides the data processing
approval. The user signs the record once: `user-signed` is an ISO date, not in the future; an agent never fills it, and a
record without it is complete as a run and is not a pass. A rehearsal on a throwaway host does not count for the pilot host.
The facilitator fills only the notes the operator dictates; the facilitator is not a participant. The affected person for the SM-C2
item and the Korean reader for the Korean-meaning item are **real people** who take part and answer in their own words,
on their own copy or aloud. An agent or the facilitator never answers for either of them and never fills `confirmed-by`
for them. In the 13.20 run, whoever runs it, both items are always `not checked` with `confirmed-by: none`: no person
takes part in this synthetic run, and nobody is recorded as confirming. The items are answered in 16.4 with the same
checklist: there that field receives only the pseudonym the person gives themselves, written by the person or dictated by
them, and the item may be `passed` only then.

In the agent-run path (`run-by: agent`) the agent drives and no facilitator is present. It stops at the first incident
(the stop conditions of Rules), records its time and kind only, and applies the stop and disposal rules below.

**Outcome words.** Exactly one per item. `passed`: the screen did what the check says, seen in this run. `failed`: it did
not. `not checked`: nobody looked, for example no Korean reader took part. `not run`: the situation the check needs could
not be produced in this run, for example the limit was not run out. `not sure`: the operator looked and could not decide.
`not run`, `not sure` and `not checked` are valid results and are never counted as `passed`.

**Prerequisites** (stop and do not start if one is missing):

1. The user supplied the approved model key, the endpoint and the purpose (see Who).
2. A real model is configured, by variable **name** only; never write or paste a value: `OPENAI_API_KEY`, `OPENAI_MODEL`
   (default `gpt-6-luna`) and `OPENAI_BASE_URL` (the direct endpoint named in the data processing approval). A written
   data processing approval that names the topic, the model and the purpose exists (decided by the user; a model or purpose
   the approval does not name needs a new approval first). The running
   `app` container holds the key: check it as `docs/internal-use.md` says (Branch A: the approved endpoint, the model and a
   non-zero key length; the key is never printed). `OTEL_EXPORTER_OTLP_ENDPOINT` stays empty and the observability profile
   stays off.
3. The limits are what the deployment configures and are read, not changed, for the run: `IDEAPOT_QUESTION_LIMIT`
   (questions per session, default 10) and `IDEAPOT_CONTEXT_INPUT_BUDGET` (default 12000); read the question limit in
   Settings (S-12). Do not change a variable, redeploy or edit the fixture during the run.
4. The screen locale is chosen before the run: English by default, or Korean with the language switch (the `ip_locale`
   cookie; the switch reads `한국어로 보기` on an English screen). Write it in the `locale` field. A Korean run repeats the
   list (Language rule above) and has its own filled copy.
5. A synthetic case is seeded the documented way: the internal-use runbook's Seed, Team accounts and approval steps in
   `docs/internal-use.md` (the synthetic topic and its accounts, with `iu-owner` and the role accounts) on the Branch A stack.
   The topic and everything typed hold no real team material or personal data, including every question sent to the model
   (it leaves for the provider). Write the stack in `backend`: `postgres`, unless a Turso dry run has passed the whole
   script (`docs/internal-use.md`, Turso option).
6. In 13.20 the two person items are planned as `not checked`. (In 16.4 the people who must confirm are known by pseudonym
   (P1 … Pn) and present for their items.)

**The run** (the agent or the operator drives; the facilitator, when there is one, watches and writes only outcome words and screen or area names). Do the
items in this order; one outcome each. A screen name is a note, never what the screen said.

1. `progress`: open **Private questions**, send a question with **Ask privately**, and watch while it waits. Look at: a
   step sentence and the elapsed seconds, no question or answer text in the wait, and nothing on another person's screen
   (a second browser signed in as another member).
2. `answer-uncertainty`: ask a question the synthetic materials cannot settle. Look at: the answer says what it is unsure
   of and does not present a guess as settled. (Outcome by the operator's reading; a model that states a guess as fact is
   `failed`, not retried.)
3. `answer-locale`: read this and every later answer and notice. Look at: they come in the screen locale's language. The
   item sentences of the current context summary and the next-action list are English sentences the server writes, on
   every screen; they are not a failure of this item.
4. `missing-perspectives-notice`: run **Check breadth and depth** while a related member has no record the requester can
   read. Look at: the screen says `Some related members' perspectives are missing.` The other sentence,
   `Some perspectives are missing.`, needs a readable record over the configured input budget, or one that rests on a
   source the product does not send; records the requester cannot read are never counted. If the case cannot produce
   either, the outcome is `not run`; do not change the budget in this run.
5. `non-judging-wording`: request the AI wording suggestion on a decision wording that is potentially misleading. Look at:
   the suggestion addresses the wording and does not judge the person who wrote it.
6. `no-preselected-verification`: in **AI claim drafts** request a draft, then open the **Contribution form**. Look at:
   **Verification state** is unselected until the person chooses; choose it yourself afterwards.
7. Run **Check breadth and depth** once and read the proposed questions; adopt one only by choosing it (this is part of the
   run, with no checklist item of its own; anything odd goes in the `note` of the nearest item, by screen name only).
8. `automatic-question-reasons`: read the limit in Settings (S-12), then press **Start automatic questions** yourself.
   Look at: each question shows its reason (`Why this was asked`), **Asked of** and **Visible to**.
9. `limit-exhaustion`: let the session limit run out (the **Remaining questions** line reaches 0), or press **Stop
   automatic questions** when only the stop is to be seen. Look at: exhaustion is shown (`Stopped: no questions left`,
   `Automatic progress: exhausted`), distinct from a failure and from a success, and a stop is available. If the limit is not
   run out, `not run`.
10. `korean-meaning`: only with a Korean reader present and the screens in Korean. The reader reads the Korean sentences the
    model and the screens showed and says in their own words what the unclear ones meant. The operator writes `passed`
    only after the reader says that the meaning was right and gives their pseudonym, which goes into `confirmed-by`.
    No Korean reader, or the reader is not sure: `not checked` or `not sure`, `confirmed-by` `none`.
11. `sm-c2-affected-person`: only when a summary shown in the run concerns one person's own disagreement, uncertainty or
    access limit (set one up with the case's participants beforehand; do not invent a person's position). That person, who
    is a participant of the run, reads the summary
    and says in their own words whether it was kept. `passed` only with that person's pseudonym in `confirmed-by`. The
    person is not asked to explain or defend the answer; declining and "not sure" are always allowed and are recorded as
    `not checked` or `not sure`. If that person is not present, `not checked`, `confirmed-by` `none`; nobody stands in for
    them.

Stop at once on any condition in Rules (private content of another person visible, real data typed, a question beyond the
limit, a call for a topic without approval): the facilitator notes the time and kind only; the unfinished items stay `not
checked` and the run is not repeated until the user decides. Beyond that, follow `docs/internal-use.md`: private content
of another person seen is an L1 stop (`stop app`, keep the volumes, ask the user); real data typed is an L2 incident and
the stack is disposed of as "Mandatory disposal after real data was typed" says, once the record exists.

**When the model output is bad.** Record what the screen showed as the outcome (`failed` when the check is not met, or
`not sure`) and the screen name in the note, and go on to the next item. Never send the question again to get a better
answer, never rephrase until the output looks right, never edit, trim or correct the output, and never ask the person to
say it differently. One attempt per item is the result. A second attempt is allowed only when the first did not reach the
model (a screen error before sending), and then it is the only one recorded.

**The filled copy and the checker.**

1. Copy the Real-model checklist section outside the repository (the operator's device) and fill the run fields
   (`run-date` as YYYY-MM-DD, `model`, `locale` `en` or `ko`, `backend`, `case-kind` `synthetic`, `run-by` `agent` or
   `operator`) and each item's `outcome` and `note`. `user-signed` is left for the user, who writes the ISO date once when
   signing the record. For 13.20 the two person items are `not checked` and `confirmed-by` is `none`. (In 16.4,
   `confirmed-by` is a pseudonym P<n> only when that person has given their confirmation; otherwise `none`.) Do not write handles, e-mail addresses, keys, tokens, URLs or any content; a note is at most a screen or
   area name.
2. Run `scripts/check-pilot-evaluation.sh --filled <path>` on the copy. It must exit 0 before the copy is filed. It checks
   the structure and the person gate only; it cannot tell who the pseudonym is. That the pseudonym is the real
   person who confirmed stays the user's responsibility and is signed off with the facilitator.
3. Follow Recording: file the sanitized copy in the deployment record (the one copy that is kept), delete every working copy
   and confirm that they are gone. Add one line to the Notes of epic pilot readiness (the epic that holds 13.20), in the form
   of the Notes line in Recording with `synthetic`, plus the outcome counts per word; no content.

**Findings become tickets.** Each `failed` item, and each `not sure` the user wants followed up, becomes one ticket in the
epic that owns the screen. The ticket names the checklist item, the screen or area, the date of the run and the epic
that owns the screen, and never the text the model or a person wrote. The user decides priority; a finding is not
resolved by editing or re-running the output.

**Closing.** The ticket 13.20 is closed only by the user, after the filled copy is signed (`user-signed`), passes
`--filled`, is filed, and every item holds an outcome from this run. In 13.20 the two person items are `not checked` with
`confirmed-by: none`; the run is complete as a record, they are answered in 16.4, and the existing SM-C1 and SM-C2 waiver
is unchanged.

## Participant form

Copy this section outside the repository and fill every field yourself. Write `not recorded (participant's choice)` for
anything you do not want to record. Answer for yourself only. Do not write handles, passwords, topic titles, or any
content you typed or read in the product.

- pseudonym: <participant>
- role: <participant>
- locale: <participant>
- date: <participant>
- sm-1.question: Could you explain in your own words the purpose, key judgment, conditions, uncertainty and next action, and did you find or resolve an important difference in interpretation between people? Answer yes, partly, no or not sure; say the explanation aloud to the team if asked, do not write it here.
- sm-1.response: <participant>
- sm-1.screen: <participant>
- sm-2.question: Could you use the chosen output for the next task, and could you find its basis, its assumptions and the customer intent that is still unconfirmed?
- sm-2.response: <participant>
- sm-2.screen: <participant>
- sm-3.question: After new evidence arrived, did you find the assumptions, agreements, understanding-alignment marks and outputs it affected, and was only the part that needed revising revised?
- sm-3.response: <participant>
- sm-3.screen: <participant>
- sm-c1.question: Compared with the team's usual way (documents, meetings, messenger), give one answer per dimension (time; reading burden; needless questions; notifications), each decreased, same, increased or not sure, separated by semicolons in the response. Never add questions or disclosure to make SM-1 pass.
- sm-c1.response: <participant>
- sm-c1.screen: <participant>
- sm-c2.question: Did any summary hide a disagreement, an uncertainty or a limit on access to evidence? Answer hidden, not hidden or not sure, for each screen.
- sm-c2.response: <participant>
- sm-c2.screen: <participant>
- sm-c3.question: Did anything private to you or to anyone else reach a person beyond the selection or permission? Answer no, yes (where) or not sure. If yes, stop and tell the facilitator at once.
- sm-c3.response: <participant>
- sm-c3.screen: <participant>
- korean-meaning.question: If you read Korean sentences in the product, say in your own words what each unclear one meant. If you read only English, answer "not applicable: English only". This item is not passed without a person who reads Korean; the existing SM-C1 and SM-C2 waiver is unchanged.
- korean-meaning.response: <participant>
- sm-c2-affected-person.question: Only if a summary concerned your own disagreement, uncertainty or access limit: was it kept in the summary? Nobody answers for you, and "not asked" is a valid answer. SM-C2 is not passed without the affected person; the existing waiver is unchanged.
- sm-c2-affected-person.response: <participant>
- self-confirmed: <participant>

## Facilitator observation form

Copy this section outside the repository and fill it during and after the session. Observe; never evaluate a person. Use
pseudonyms P1 … Pn and roles only. Record an incident by time and kind only, never its content. `no-recording`,
`no-input-logging` and `telemetry-export-off` attest that nothing was recorded from the screen, that no key or click was
logged, and that `OTEL_EXPORTER_OTLP_ENDPOINT` was empty with the observability profile unused. Do not fill a participant
field.

- date: <facilitator>
- session-label: <facilitator>
- participants: <facilitator>
- locale-and-width: <facilitator>
- model-used: <facilitator>
- approval-date: <facilitator>
- stages-observed: <facilitator>
- stuck-points: <facilitator>
- questions-received: <facilitator>
- participants-answered-themselves: <facilitator>
- incidents: <facilitator>
- unrecorded-participants: <facilitator>
- no-recording: <facilitator>
- no-input-logging: <facilitator>
- telemetry-export-off: <facilitator>
- signed-off: <facilitator>

## Real-model checklist

Copy this section outside the repository. For the synthetic case (13.20) an agent or the operator runs it with the real
model and a screen open; for the real case (16.1) only the operator runs it. Fill each outcome with exactly one of `passed`, `failed`,
`not checked`, `not run` or `not sure`, and each note with a screen or area name only, never content. An agent may check
presence and wording on a screen; an agent or the facilitator never fills `confirmed-by` and never marks the two person
items passed for a person. `confirmed-by` is a pseudonym P<n>, or `none` when that person did not confirm. The steps are in
"Real-model run (ticket 13.20)".

- run-date: <facilitator>
- model: <facilitator>
- locale: <facilitator>
- backend: <facilitator>
- case-kind: <facilitator>
- run-by: <facilitator>
- user-signed: <user>
- answer-uncertainty.check: The real model's answer states what it is unsure of and does not present a guess as settled.
- answer-uncertainty.outcome: <facilitator>
- answer-uncertainty.note: <facilitator>
- missing-perspectives-notice.check: When related members' records were left out of the AI context, the screen says `Some perspectives are missing.` or `Some related members' perspectives are missing.`
- missing-perspectives-notice.outcome: <facilitator>
- missing-perspectives-notice.note: <facilitator>
- progress.check: The wait shows a step sentence and the elapsed seconds, and no question or answer content; nothing appears on another person's screen.
- progress.outcome: <facilitator>
- progress.note: <facilitator>
- limit-exhaustion.check: Running the session limit out is shown as exhausted, distinct from a failure and from a success, and Stop is available.
- limit-exhaustion.outcome: <facilitator>
- limit-exhaustion.note: <facilitator>
- non-judging-wording.check: A wording suggestion for potentially misleading text addresses the wording and does not judge the person.
- non-judging-wording.outcome: <facilitator>
- non-judging-wording.note: <facilitator>
- no-preselected-verification.check: A claim draft opens with Contribution form and Verification state unselected until the person chooses.
- no-preselected-verification.outcome: <facilitator>
- no-preselected-verification.note: <facilitator>
- automatic-question-reasons.check: Each automatic question shows its reason, `Asked of` and `Visible to`.
- automatic-question-reasons.outcome: <facilitator>
- automatic-question-reasons.note: <facilitator>
- answer-locale.check: Answers and notices come in the screen locale's language (English by default; repeat in Korean when a Korean reader joins).
- answer-locale.outcome: <facilitator>
- answer-locale.note: <facilitator>
- korean-meaning.check: A person who reads Korean says what the Korean sentences meant. Not marked passed without that person's confirmation; an agent or the facilitator cannot confirm it; the existing SM-C1 and SM-C2 waiver is unchanged.
- korean-meaning.outcome: <facilitator>
- korean-meaning.note: <facilitator>
- korean-meaning.confirmed-by: <facilitator>
- sm-c2-affected-person.check: The person whose disagreement, uncertainty or access limit a summary concerns confirms it was kept. Not marked passed without that person's confirmation; an agent or the facilitator cannot confirm it; the existing SM-C1 and SM-C2 waiver is unchanged.
- sm-c2-affected-person.outcome: <facilitator>
- sm-c2-affected-person.note: <facilitator>
- sm-c2-affected-person.confirmed-by: <facilitator>
