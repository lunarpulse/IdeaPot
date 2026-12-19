# Pilot evaluation

How the pilot's success measures are confirmed by the people who use the product: SM-1, SM-2 and SM-3 (did it help the
team understand and decide), and SM-C1, SM-C2 and SM-C3 (did it add burden, hide a disagreement or uncertainty, or
disclose anything it should not). This file holds the rules, the procedure, a blank participant form, a blank
facilitator observation form and a blank real-model checklist (ticket 13.9). It is used by the real-model run on a
synthetic case (13.20) and by the real case (16.1).

The committed file is an **unfilled template**. Never fill it in place: copy it outside the repository (see Recording) and
fill the copy. `scripts/check-pilot-evaluation.sh --template` checks that this committed file is still a complete,
unfilled template; `--self-test` tests the checker. Both run in `cargo xtask verify`. Filled copies are not checked by
the script. The checker is offline and only reads the file.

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
   - The real-model checklist (below) is run **once on a synthetic case** by the operator as 13.20, with the real model,
     after the SM-C1 record of 14.10 exists.
   - The evaluation of the **real case** is run as 16.1, after the pilot readiness steps (13.15, 13.16, 13.17), the
     13.20 checklist run and the audit and deletion epic are done, and the DF-3 data processing approval for the topic is
     recorded.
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
   writes only `passed`, `failed` or `not checked` and a screen or area name. The two items that need a person
   (Korean sentence meaning and the affected person's SM-C2 confirmation) are filled only after that person has answered.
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

Copy this section outside the repository. The operator runs it with the real model and a screen open, once on a
synthetic case (13.20) and again for the real case. Fill each outcome with `passed`, `failed` or `not checked`, and each
note with a screen or area name only, never content. An agent may check presence and wording on a screen; an agent or the
facilitator never fills `confirmed-by` and never marks the two person items passed for a person.

- run-date: <facilitator>
- model: <facilitator>
- locale: <facilitator>
- backend: <facilitator>
- case-kind: <facilitator>
- run-by: <facilitator>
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
