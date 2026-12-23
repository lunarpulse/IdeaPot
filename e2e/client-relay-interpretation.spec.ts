import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  clientOpinionKind, clientOpinions, clientQuestion, clientRelay, clientRelayAt, clientRelayRead, clientStatement, cliLive, commandId,
  commitWorkbench, conflict, duplicateStatement, events, expectFormOutcome, expectFormStatus, fillClientOpinion, form, formOpener, formRegion, goToArea, impactChange, impactReview,
  interpretations, live, noInterpretation, noLeaks, noSuchStatement, notificationKeys, onlyIds, openClientRelay, openEvidence, openImpactReview,
  poseClientQuestion, probe, readAgainButton, readyClientRelay, recordAnchor, recordClientAnswer, recordClientOpinion, relaySubmit, relaySummary, reloadClientRelay, reloadWorkbench, replay,
  routes, run, seedTopicAccounts, setupDecisionTopic, statementChoice, statementCitations, teamInterpretation, tooManyStatements, topicLine, topicRevoked, utcDay,
  utcMidnight, uuid, workbenchRead,
  formUnknown, recordCitationHelp, register, answerKind, expectUnknownTarget, refusalCode,
} from "./support";
import type { ClientOpinionResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type Citation = { statement: number; version: number };
type Mark = { claim: { claim_id: string; version: number } };
type PoseRequest = { command_id: string; topic_id: string; question: string };
type AnswerRequest = { command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type OpinionRequest = { command_id: string; topic_id: string; quote: string; speaker: string; channel: string; source_time_micros: number; changes?: Mark[] };
type RecordClaimAction = {
  RecordClaim: { body: string; form: string; state: string; evidence: unknown[]; condition: string | null; scope: string | null; review_result: string | null; interprets?: Citation[] };
};
type ReviewClaimAction = {
  ReviewClaim: { claim_id: string; version: number; condition: string | null; state: string; evidence: unknown[]; result: string; interprets?: Citation[] };
};
type Interpretation = { claim_id: string; version: number; text: string; state: string; author: string };
type StatementRead = {
  statement: number; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string; topic_version: number; recorded_at_micros: number;
  context_change?: unknown; interpretations?: Interpretation[];
};
type ClientRelayView = {
  schema_version: number; topic_version: number; read_at_micros: number;
  questions: ({ question: number; answers: StatementRead[] } & Record<string, unknown>)[];
  opinions?: StatementRead[];
} & Record<string, unknown>;
type Candidate = { statement: number; version: number; kind: "answer" | "opinion"; question: number | null; recorder: string; source_time_micros: number };
type ClaimRead = { claim_id: string; version: number; body: string; state: string; interprets?: Citation[] } & Record<string, unknown>;
type WorkbenchView = { claims: ClaimRead[]; client_statements?: Candidate[] } & Record<string, unknown>;
type ImpactReviewRead = { topic_version: number; changes: ({ topic_version: number; causes: string[]; client_statement?: Record<string, unknown> } & Record<string, unknown>)[] };
type Lost = { request: Request; body: string; ok: boolean; text: string };

// Exact S-11, S-02 and S-09 strings (crates/web/src/i18n/en.rs, crates/web/src/workbench.rs, crates/domain/src/client_relay.rs).
const conditional = "Conditional assumption";
const reviewCitationHelp = "Current citations start selected. Unchecking removes a citation; the client statement itself does not change.";
const claimInterpretation = `${teamInterpretation} of:`;
const noEvidence = "Not committed: verified facts require at least one readable evidence item. Your inputs are retained.";
const formerMember = "a former member";
const opinionKeys = ["channel", "command_id", "quote", "source_time_micros", "speaker", "topic_id"];
const markedOpinionKeys = ["changes", ...opinionKeys].sort();
const opinionResultKeys = ["cursor", "statement"];
const markedOpinionResultKeys = ["context_topic_version", ...opinionResultKeys].sort();
const candidateKeys = ["kind", "question", "recorder", "source_time_micros", "statement", "version"];
const interpretationKeys = ["author", "claim_id", "state", "text", "version"];
const recordClaimKeys = ["body", "condition", "evidence", "form", "interprets", "review_result", "scope", "state"];
const reviewClaimKeys = ["claim_id", "condition", "evidence", "result", "state", "version"];
const impactStatementKeys = ["channel", "kind", "question", "quote", "recorded_at_micros", "recorder", "source_time_micros", "speaker", "statement", "targets", "topic_version"];

/** The S-11 line under an interpretation: the claim's current state, its author and its current version. */
const byLine = (state: string, author: string, version: number) => `${state} · Written by ${author} · claim v${version}`;
/** Every client statement of an S-11 read: the answers under their questions, then the opinions. */
const statements = (view: ClientRelayView): StatementRead[] => [...view.questions.flatMap(question => question.answers), ...(view.opinions ?? [])];
const citedBy = (view: ClientRelayView, statement: number) => statements(view).find(item => item.statement === statement)?.interpretations ?? [];
/** The statements of a read as recorded, without what the team or a context change added beside them. */
const bare = (view: ClientRelayView) => statements(view)
  .map(item => Object.fromEntries(Object.entries(item).filter(([key]) => key !== "interpretations" && key !== "context_change")))
  .sort((left, right) => Number(left.statement) - Number(right.statement));
/**
 * Moves the open topic screen to the evidence and claims area through the navigation (a router move inside the frame) and reads the topic
 * again there, so the area shows a workbench read issued now (as the document load of the earlier `← Topic` link did).
 */
async function backToEvidence(page: Page) {
  await goToArea(page, "evidence");
  await reloadWorkbench(page);
}
/**
 * Moves to S-11 from the overview's client relay line (`Open Client relay`, a router move inside the frame): the area is ready once the frame's
 * client relay read, started on the area's first visit and kept live since, is applied.
 */
async function relayFromOverview(page: Page, topic: string) {
  await goToArea(page, "overview");
  await relaySummary(page).getByRole("link", { name: "Open Client relay", exact: true }).click();
  await page.waitForURL(url => url.pathname === routes.clientRelay(topic));
  await readyClientRelay(page);
}

/** Interpretation `index` (from 1) under statement `statement` of the open S-11: its label, the claim text, the state line and the S-02 link. */
async function expectInterpretation(page: Page, topic: string, statement: number, index: number, claim: { id: string; text: string; by: string }) {
  const id = `client-statement-${statement}-interpretation-${index}`;
  const item = interpretations(page, statement).nth(index - 1);
  await expect(item).toHaveAttribute("id", id);
  await expect(item).toHaveAttribute("data-record-kind", "team_interpretation");
  await expect(item.locator(`#${id}-label`)).toHaveText(teamInterpretation);
  await expect(item.locator(`#${id}-text`)).toHaveText(claim.text);
  await expect(item.locator(`#${id}-by`)).toHaveText(claim.by);
  const link = item.locator(`a#${id}-claim`);
  await expect(link).toHaveText("Open claim");
  await expect(link).toHaveAttribute("href", `${routes.evidence(topic)}#${recordAnchor("claim", claim.id)}`);
}

test("a member who is not related records a client answer and an opinion, two related members interpret them on S-02, and every S-11 shows the statements and the team's interpretations apart, live, while reviews change only the interpretations", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-interpretation", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const text = {
      question: `Which teams use the pilot first ${unique}?`,
      answer: `Only the finance team uses it at first ${unique}.`,
      opinion: `Honestly, we would rather wait for the audit ${unique}.`,
      speaker: `Ms. Han, client PM ${unique}`,
      p: `The client limits the pilot to finance ${unique}`,
      pCondition: `Confirm with the client PM ${unique}`,
      q: `The client may delay the pilot for the audit ${unique}`,
      verified: `The client confirmed finance only ${unique}`,
    };

    // The owner stays on S-02 (the evidence and claims area): its topic version line is the baseline, and the claim form has evidence
    // but nothing to cite yet.
    await goToArea(owner, "evidence");
    const versionLine = await topicLine(owner).innerText();
    const a = Number(versionLine.match(/Topic v(\d+)$/)![1]);
    const empty = await form(owner, "Record claim");
    await expect(empty.getByRole("group", { name: "Readable evidence", exact: true })).toBeVisible();
    await expect(statementCitations(empty)).toHaveCount(0);

    // The consultant opens S-11 from the overview's link, the observer directly; the consultant records question 1 and the client's answer (statement 1).
    await relayFromOverview(consultant, topic);
    await openClientRelay<ClientRelayView>(observer, topic);
    await expect(clientRelay(consultant).locator("#client-opinions-none")).toHaveText("No client opinions in this topic yet.");
    await probe(consultant);
    const posed = await poseClientQuestion<PoseRequest>(consultant, text.question);
    expect(posed.result).toMatchObject({ question: 1, statement: null });
    const answered = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: text.answer, speaker: text.speaker, channel: "email", date });
    expect(answered.result).toMatchObject({ question: 1, statement: 1 });

    // The consultant records what the client said on their own: an opinion with the exact request and result keys, as statement 2.
    const ownerSeesStatements = workbenchRead<WorkbenchView>(owner, value => value.client_statements?.length === 2);
    const observerSeesOpinion = clientRelayRead<ClientRelayView>(observer, value => (value.opinions ?? []).length === 1);
    const opinion = await recordClientOpinion<OpinionRequest>(consultant, { quote: text.opinion, speaker: text.speaker, channel: "meeting", date });
    expect(Object.keys(opinion.payload.request).sort()).toEqual(opinionKeys);
    expect(opinion.payload.request).toEqual({
      command_id: commandId, topic_id: topic, quote: text.opinion, speaker: text.speaker, channel: "meeting", source_time_micros: utcMidnight(date),
    });
    expect(Object.keys(opinion.result).sort()).toEqual(opinionResultKeys);
    expect(opinion.result).toMatchObject({ statement: 2 });
    await expectFormOutcome(consultant, "client-opinion", "Client opinion recorded as statement 2.");
    await expect(clientStatement(consultant, 2)).toBeFocused();
    await observerSeesOpinion;

    // Both S-11 show the opinion apart from the answer, each with its own label and no team interpretation, at the same topic version.
    for (const page of [consultant, observer]) {
      const list = clientOpinions(page);
      await expect(list).toBeVisible(live);
      expect(await list.locator(":scope > li").evaluateAll(items => items.map(item => item.id))).toEqual(["client-statement-2"]);
      const item = clientStatement(page, 2);
      await expect(item).toHaveAttribute("data-record-kind", "client_opinion");
      await expect(item.locator("#client-statement-2-kind")).toHaveText(clientOpinionKind);
      await expect(item.locator("blockquote#client-statement-2-quote")).toHaveText(text.opinion);
      await expect(item.locator("#client-statement-2-source")).toHaveText(`Said by ${text.speaker} · Meeting · said on ${date} UTC`);
      await expect(item.locator("#client-statement-2-recorder")).toHaveText(new RegExp(`^Recorded by ${CONSULTANT} at Topic v${a} · .+ UTC$`));
      const answers = clientQuestion(page, 1).locator("ul#client-question-1-answers > li");
      await expect(answers).toHaveCount(1);
      await expect(answers).toHaveAttribute("id", "client-statement-1");
      await expect(answers).toHaveAttribute("data-record-kind", "client_answer");
      await expect(clientStatement(page, 1).locator("#client-statement-1-kind")).toHaveText(answerKind);
      for (const statement of [1, 2]) {
        await expect(clientRelay(page).locator(`h4#client-statement-${statement}-interpretations-heading`)).toHaveText("Team interpretations");
        const none = clientRelay(page).locator(`#client-statement-${statement}-interpretations-none`);
        await expect(none).toHaveText(noInterpretation);
        await expect(none).toHaveAttribute("data-record-kind", "no_team_interpretation");
        await expect(interpretations(page, statement)).toHaveCount(0);
      }
      // Positive control first: the opinion list is shown, so its empty line is gone.
      await expect(clientRelay(page).locator("#client-opinions-none")).toHaveCount(0);
      await clientRelayAt(page, a);
    }

    // The owner's open S-02 offers both statements to cite, by number, kind, date and recorder only, without reloading.
    const seen = await ownerSeesStatements;
    expect(seen.value.client_statements).toEqual([
      { statement: 1, version: 1, kind: "answer", question: 1, recorder: CONSULTANT, source_time_micros: utcMidnight(date) },
      { statement: 2, version: 1, kind: "opinion", question: null, recorder: CONSULTANT, source_time_micros: utcMidnight(date) },
    ]);
    for (const candidate of seen.value.client_statements!) expect(Object.keys(candidate).sort()).toEqual(candidateKeys);
    expect(seen.text).not.toContain(text.answer);
    expect(seen.text).not.toContain(text.opinion);
    const choices = { answer: statementChoice(1, "answer", 1, date, CONSULTANT), opinion: statementChoice(2, "opinion", null, date, CONSULTANT) };
    // The form is reopened on every poll in case a live re-render closed its disclosure.
    await expect.poll(async () => statementCitations(await form(owner, "Record claim")).getByRole("checkbox").count(), live).toBe(2);
    const record = await form(owner, "Record claim");
    const cite = statementCitations(record);
    for (const [index, name] of [choices.answer, choices.opinion].entries()) {
      await expect(cite.getByRole("checkbox").nth(index)).toHaveAccessibleName(name);
      await expect(cite.getByRole("checkbox", { name, exact: true })).not.toBeChecked();
    }
    await expect(record.getByText(recordCitationHelp, { exact: true })).toHaveCount(1);
    await expect(record.getByText(reviewCitationHelp, { exact: true })).toHaveCount(0);
    await expect(topicLine(owner)).toHaveText(versionLine);

    // The owner records claim P interpreting statement 1; the action carries the cited numbers and versions.
    const consultantSeesBoth = clientRelayRead<ClientRelayView>(consultant, value => citedBy(value, 1).length === 2 && citedBy(value, 2).length === 1);
    await record.getByLabel("Claim body", { exact: true }).fill(text.p);
    await record.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await record.getByRole("combobox", { name: "Verification state", exact: true }).selectOption(conditional);
    await record.getByLabel("Confirmation condition", { exact: true }).fill(text.pCondition);
    await cite.getByRole("checkbox", { name: choices.answer, exact: true }).check();
    const p = await commitWorkbench<RecordClaimAction>(owner, record, "Record claim");
    const pAction = p.payload.request.action.RecordClaim;
    expect(Object.keys(pAction).sort()).toEqual(recordClaimKeys);
    expect(pAction.interprets).toEqual([{ statement: 1, version: 1 }]);
    const P = p.result.target_id;

    // The observer records claim Q, checking statement 2 before statement 1; the browser sends them in ascending order.
    await openEvidence(observer, topic);
    const observed = await form(observer, "Record claim");
    await observed.getByLabel("Claim body", { exact: true }).fill(text.q);
    await observed.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await observed.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await statementCitations(observed).getByRole("checkbox", { name: choices.opinion, exact: true }).check();
    await statementCitations(observed).getByRole("checkbox", { name: choices.answer, exact: true }).check();
    const q = await commitWorkbench<RecordClaimAction>(observer, observed, "Record claim");
    expect(q.payload.request.action.RecordClaim.interprets).toEqual([{ statement: 1, version: 1 }, { statement: 2, version: 1 }]);
    const Q = q.result.target_id;
    await openClientRelay<ClientRelayView>(observer, topic);
    await consultantSeesBoth;

    // Both S-11 show each statement's interpretations apart from it, in claim record order, with state, author and claim version.
    const pLine = { id: P, text: text.p, by: byLine(conditional, OWNER, 1) };
    const qLine = { id: Q, text: text.q, by: byLine("Uncertainty", OBSERVER, 1) };
    for (const page of [consultant, observer]) {
      await expect(interpretations(page, 1)).toHaveCount(2, live);
      await expectInterpretation(page, topic, 1, 1, pLine);
      await expectInterpretation(page, topic, 1, 2, qLine);
      await expect(interpretations(page, 2)).toHaveCount(1);
      await expectInterpretation(page, topic, 2, 1, qLine);
      // Positive control first: statement 1 lists its interpretations, so its empty line is gone.
      await expect(clientRelay(page).locator("#client-statement-1-interpretations-none")).toHaveCount(0);
      await expect(clientStatement(page, 1).locator("#client-statement-1-kind")).toHaveText(answerKind);
      await expect(clientStatement(page, 2).locator("#client-statement-2-kind")).toHaveText(clientOpinionKind);
      await clientRelayAt(page, a);
    }
    const reads = [await reloadClientRelay<ClientRelayView>(consultant), await reloadClientRelay<ClientRelayView>(observer)];
    expect({ ...reads[0], read_at_micros: 0 }).toEqual({ ...reads[1], read_at_micros: 0 });
    const pRead = { claim_id: P, version: 1, text: text.p, state: conditional, author: OWNER };
    const qRead = { claim_id: Q, version: 1, text: text.q, state: "Uncertainty", author: OBSERVER };
    expect(citedBy(reads[0], 1)).toEqual([pRead, qRead]);
    expect(citedBy(reads[0], 2)).toEqual([qRead]);
    for (const item of [...citedBy(reads[0], 1), ...citedBy(reads[0], 2)]) expect(Object.keys(item).sort()).toEqual(interpretationKeys);
    // The only identifiers are the two claims S-02 already shows every member.
    for (const read of reads) onlyIds(JSON.stringify(read), unique, [P, Q]);
    const before = bare(reads[0]);
    expect(before.map(item => item.statement)).toEqual([1, 2]);

    // The consultant's S-02 marks both claims as team interpretations and links each cited statement to S-11.
    const consultantWorkbench = workbenchRead<WorkbenchView>(consultant, value => value.claims.length === 2);
    await backToEvidence(consultant);
    const loaded = await consultantWorkbench;
    expect(loaded.value.claims.find(claim => claim.claim_id === P)?.interprets).toEqual([{ statement: 1, version: 1 }]);
    expect(loaded.value.claims.find(claim => claim.claim_id === Q)?.interprets).toEqual([{ statement: 1, version: 1 }, { statement: 2, version: 1 }]);
    const pAnchor = recordAnchor("claim", P);
    const qAnchor = recordAnchor("claim", Q);
    const pArticle = consultant.locator(`li.claim-record#${pAnchor}`);
    const pMarker = pArticle.locator(`p#${pAnchor}-interpretation`);
    await expect(pMarker).toHaveText(claimInterpretation);
    await expect(pMarker).toHaveAttribute("data-record-kind", "team_interpretation");
    await expect(pArticle.locator(`ul#${pAnchor}-interprets a`)).toHaveText(["Client statement 1 (client answer to question 1)"]);
    await expect(pArticle.locator(`ul#${pAnchor}-interprets a`)).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
    const qLinks = consultant.locator(`li.claim-record#${qAnchor} ul#${qAnchor}-interprets a`);
    await expect(consultant.locator(`p#${qAnchor}-interpretation`)).toHaveText(claimInterpretation);
    await expect(qLinks).toHaveText(["Client statement 1 (client answer to question 1)", "Client statement 2 (client opinion)"]);
    await expect(qLinks.nth(0)).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
    await expect(qLinks.nth(1)).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-2`);
    await relayFromOverview(consultant, topic);

    // The owner reviews P without touching its citation: the action has no `interprets`, and only the interpretation line changes.
    const observerSeesReview = clientRelayRead<ClientRelayView>(observer, value => citedBy(value, 1)[0]?.version === 2);
    const review = await form(owner.locator(`li.claim-record#${pAnchor}`), "Review claim");
    const reviewCite = statementCitations(review);
    await expect(reviewCite.getByRole("checkbox", { name: choices.answer, exact: true })).toBeChecked();
    await expect(reviewCite.getByRole("checkbox", { name: choices.opinion, exact: true })).not.toBeChecked();
    await expect(review.getByText(reviewCitationHelp, { exact: true })).toHaveCount(1);
    await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await review.getByLabel("Review result", { exact: true }).fill(`The client PM has not confirmed it yet ${unique}`);
    const reviewed = await commitWorkbench<ReviewClaimAction>(owner, review, "Review claim");
    expect(Object.keys(reviewed.payload.request.action.ReviewClaim).sort()).toEqual(reviewClaimKeys);
    const afterReview = await observerSeesReview;
    await expect(clientRelay(observer).locator("#client-statement-1-interpretation-1-by")).toHaveText(byLine("Uncertainty", OWNER, 2), live);
    await expectInterpretation(observer, topic, 1, 2, qLine);
    expect(citedBy(afterReview.value, 1)).toEqual([{ ...pRead, version: 2, state: "Uncertainty" }, qRead]);
    expect(bare(afterReview.value)).toEqual(before);

    // The observer reviews Q and unchecks statement 2: only that interpretation goes, and the statements stay as they were.
    const consultantSeesUncited = clientRelayRead<ClientRelayView>(consultant, value => citedBy(value, 2).length === 0 && citedBy(value, 1).length === 2);
    await openEvidence(observer, topic);
    const narrowed = await form(observer.locator(`li.claim-record#${qAnchor}`), "Review claim");
    const narrowedCite = statementCitations(narrowed);
    await expect(narrowedCite.getByRole("checkbox", { name: choices.answer, exact: true })).toBeChecked();
    await expect(narrowedCite.getByRole("checkbox", { name: choices.opinion, exact: true })).toBeChecked();
    await narrowedCite.getByRole("checkbox", { name: choices.opinion, exact: true }).uncheck();
    await narrowed.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await narrowed.getByLabel("Review result", { exact: true }).fill(`The opinion is about timing, not scope ${unique}`);
    const uncited = await commitWorkbench<ReviewClaimAction>(observer, narrowed, "Review claim");
    expect(uncited.payload.request.action.ReviewClaim.interprets).toEqual([{ statement: 1, version: 1 }]);
    const afterUncite = await consultantSeesUncited;
    await expect(interpretations(consultant, 2)).toHaveCount(0, live);
    await expect(clientRelay(consultant).locator("#client-statement-2-interpretations-none")).toHaveText(noInterpretation);
    await expect(interpretations(consultant, 1)).toHaveCount(2);
    await expectInterpretation(consultant, topic, 1, 2, { ...qLine, by: byLine("Uncertainty", OBSERVER, 2) });
    expect(bare(afterUncite.value)).toEqual(before);

    // A verified fact that cites only a client statement, without readable evidence, is not sent: the form says what is missing.
    await backToEvidence(consultant);
    const fact = await form(consultant, "Record claim");
    await fact.getByLabel("Claim body", { exact: true }).fill(text.verified);
    await fact.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await fact.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
    await fact.getByLabel("Review result", { exact: true }).fill(`The client said so in the meeting ${unique}`);
    await statementCitations(fact).getByRole("checkbox", { name: choices.answer, exact: true }).check();
    let factPosts = 0;
    const countFactPost = (request: Request) => {
      if (request.method() === "POST" && request.url().includes("submit_workbench")) factPosts++;
    };
    consultant.on("request", countFactPost);
    await fact.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(fact.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(fact.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAccessibleDescription("A verified fact requires readable evidence");
    consultant.off("request", countFactPost);
    expect(factPosts).toBe(0);
    await expect(consultant.locator("section[aria-labelledby=claims-heading] > ul.claim-list > li.claim-record")).toHaveCount(2);
    await expect(consultant.getByRole("heading", { name: text.verified, exact: true })).toHaveCount(0);
    await relayFromOverview(consultant, topic);
    const settled = await reloadClientRelay<ClientRelayView>(consultant);
    expect(citedBy(settled, 1).map(item => item.claim_id)).toEqual([P, Q]);
    await expect(interpretations(consultant, 1)).toHaveCount(2);

    // Notifications: content-free `claim` and `client_relay` only, and the topic version never moved.
    const forTopic = async () => (await events(consultant)).filter(entry => entry.notification.topic_id === topic);
    await expect.poll(async () => (await forTopic()).filter(entry => entry.notification.kind === "claim").length, live).toBeGreaterThanOrEqual(3);
    await expect.poll(async () => (await forTopic()).filter(entry => entry.notification.kind === "client_relay").length, live).toBeGreaterThanOrEqual(3);
    expect([...new Set((await forTopic()).map(entry => entry.notification.kind))].sort()).toEqual(["claim", "client_relay"]);
    for (const entry of await forTopic()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
    const stream = JSON.stringify(await events(consultant));
    for (const secret of [text.answer, text.opinion, text.p]) expect(stream).not.toContain(secret);
    await clientRelayAt(consultant, a);
    await expect(topicLine(owner)).toHaveText(versionLine);
  } finally { await fixture.close(); }
});

test("citations are checked against this topic's client relay: another topic's number, an unknown number and version 0 are refused alike, a later version conflicts, too many or repeated citations write nothing, and a nonmember or removed member gets not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const outside = { x: "", y: "", yTitle: "", ownerId: "", memo: "" };
  const fixture = await setupDecisionTopic(browser, "client-interpretation-checked", (directory, seeded, unique) => {
    // One readable material of topic T, so a verified fact can cite evidence.
    outside.memo = `Interpretation evidence ${unique}`;
    register(directory, seeded, outside.memo);
    // Topic X has the consultant as a member and two opinions of its own; topic Y is the owner's alone.
    const x = seedTopicAccounts(directory, `client-interpretation-x-${unique}`, {
      owner: OWNER, title: `Client interpretation X ${unique}`, purpose: "Keep another topic of the consultant", members: [CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns topic X ${unique}` }],
    });
    outside.x = x.topic;
    outside.ownerId = x.accountId(OWNER);
    outside.yTitle = `Client interpretation Y ${unique}`;
    outside.y = seedTopicAccounts(directory, `client-interpretation-y-${unique}`, {
      owner: OWNER, title: outside.yTitle, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: `Owns topic Y ${unique}` }],
    }).topic;
  });
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const speaker = `Mr. Park, client lead ${unique}`;

    // Topic X gets statements 1 and 2; topic T gets only statement 1.
    await openClientRelay<ClientRelayView>(consultant, outside.x);
    for (const [index, quote] of [`The X rollout can wait ${unique}.`, `X needs the audit first ${unique}.`].entries()) {
      const recorded = await recordClientOpinion<OpinionRequest>(consultant, { quote, speaker, channel: "call", date });
      expect(recorded.result).toMatchObject({ statement: index + 1 });
    }
    await openClientRelay<ClientRelayView>(consultant, topic);
    const own = await recordClientOpinion<OpinionRequest>(consultant, { quote: `We only need the finance team ${unique}.`, speaker, channel: "email", date });
    expect(own.result).toMatchObject({ statement: 1 });

    // The consultant records claim C interpreting T's statement 1; its request R is the template for every refused retry below.
    await openEvidence(consultant, topic);
    const record = await form(consultant, "Record claim");
    const body = `Finance is the client's whole scope ${unique}`;
    await record.getByLabel("Claim body", { exact: true }).fill(body);
    await record.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Insight");
    await record.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await expect(statementCitations(record).getByRole("checkbox")).toHaveCount(1);
    await statementCitations(record).getByRole("checkbox", { name: statementChoice(1, "opinion", null, date, CONSULTANT), exact: true }).check();
    const R = await commitWorkbench<RecordClaimAction>(consultant, record, "Record claim");
    expect(R.payload.request.action.RecordClaim.interprets).toEqual([{ statement: 1, version: 1 }]);
    const C = R.result.target_id;
    const cite = (interprets: Citation[], command_id: string = randomUUID()) => ({
      request: { ...R.payload.request, command_id, action: { RecordClaim: { ...R.payload.request.action.RecordClaim, interprets } } },
    });
    const send = (interprets: Citation[], command_id?: string) => replay(consultant, R.request, cite(interprets, command_id));

    // The server stays the authority: a verified fact the form lets through, whose evidence is dropped on the wire, is refused in the
    // server's wording, tied to the evidence group, with the inputs kept and the focus on the group.
    const verified = await form(consultant, "Record claim");
    await verified.getByLabel("Claim body", { exact: true }).fill(`${body} (verified)`);
    await verified.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await verified.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
    await verified.getByLabel("Review result", { exact: true }).fill(`Checked with the client ${unique}`);
    await verified.getByRole("checkbox", { name: `${outside.memo} v1`, exact: true }).check();
    // A client statement is cited too: it is not evidence, so the refusal stays about the evidence.
    await statementCitations(verified).getByRole("checkbox", { name: statementChoice(1, "opinion", null, date, CONSULTANT), exact: true }).check();
    let strippedInterprets: unknown;
    await consultant.route("**/*submit_workbench*", async route => {
      const data = route.request().postDataJSON();
      data.request.action.RecordClaim.evidence = [];
      strippedInterprets = data.request.action.RecordClaim.interprets;
      await route.continue({ postData: JSON.stringify(data) });
    }, { times: 1 });
    const [stripped] = await Promise.all([
      consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_workbench")),
      verified.getByRole("button", { name: "Record claim", exact: true }).click(),
    ]);
    expect(stripped.ok()).toBe(false);
    expect(strippedInterprets).toEqual([{ statement: 1, version: 1 }]);
    await expect(verified.getByRole("alert")).toHaveText(noEvidence);
    await expect(verified.getByRole("group", { name: "Readable evidence", exact: true })).toHaveAccessibleDescription("verified facts require at least one readable evidence item");
    await expect(verified.getByRole("checkbox", { name: `${outside.memo} v1`, exact: true })).toBeFocused();
    await expect(verified.getByLabel("Claim body", { exact: true })).toHaveValue(`${body} (verified)`);

    // A number only topic X has, an unknown number and version 0 all get the same answer, without an identifier.
    const foreign = await send([{ statement: 2, version: 1 }]);
    const unknown = await send([{ statement: 999, version: 1 }]);
    const zero = await send([{ statement: 1, version: 0 }]);
    expect(unknown.ok).toBe(false);
    expect(refusalCode(unknown.text)).toEqual("UnknownClientStatement");
    expect(unknown.text).not.toMatch(uuid);
    expect(foreign).toEqual(unknown);
    expect(zero).toEqual(unknown);
    // A version the statement does not have yet conflicts; too many and repeated citations are refused by name.
    const later = await send([{ statement: 1, version: 2 }]);
    expect(later.ok).toBe(false);
    expect(refusalCode(later.text)).toEqual("ContextChanged");
    const many = await send(Array.from({ length: 9 }, (_, index) => ({ statement: index + 1, version: 1 })));
    expect(many.ok).toBe(false);
    expect(refusalCode(many.text)).toEqual("TooManyClientStatements");
    const twice = await send([{ statement: 1, version: 1 }, { statement: 1, version: 1 }]);
    expect(twice.ok).toBe(false);
    expect(refusalCode(twice.text)).toEqual("DuplicateClientStatement");
    // R's own command with the citation removed is a different request under the same key.
    const differing = await send([], R.payload.request.command_id);
    expect(differing.ok).toBe(false);
    expect(refusalCode(differing.text)).toEqual("ContextChanged");

    // Nothing was written: one claim on S-02, and statement 1 on S-11 is interpreted by C alone.
    const unchanged = workbenchRead<WorkbenchView>(consultant, () => true);
    await readAgainButton(consultant).click();
    const workbenchAfter = await unchanged;
    expect(workbenchAfter.value.claims.map(claim => [claim.claim_id, claim.interprets])).toEqual([[C, [{ statement: 1, version: 1 }]]]);
    await openClientRelay<ClientRelayView>(owner, topic);
    const relayAfter = await reloadClientRelay<ClientRelayView>(owner);
    expect(citedBy(relayAfter, 1).map(item => item.claim_id)).toEqual([C]);
    await expect(interpretations(owner, 1)).toHaveCount(1);
    await expectInterpretation(owner, topic, 1, 1, { id: C, text: body, by: byLine("Uncertainty", CONSULTANT, 1) });

    // A topic the consultant is not a member of answers like an unknown topic.
    const nonmember = await replay(consultant, R.request, { request: { ...cite([{ statement: 1, version: 1 }]).request, topic_id: outside.y } });
    const missingTopic = await replay(consultant, R.request, { request: { ...cite([{ statement: 1, version: 1 }]).request, topic_id: randomUUID() } });
    expect(nonmember.ok).toBe(false);
    expectUnknownTarget(nonmember.text);
    expect(nonmember).toEqual(missingTopic);
    expect(nonmember.text).not.toContain(outside.y);
    await noLeaks(consultant, [outside.yTitle]);

    // Replay is authorized first: once the consultant is removed, R itself is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    const revoked = await replay(consultant, R.request, R.payload);
    expect(revoked.ok).toBe(false);
    expectUnknownTarget(revoked.text);
    expect(revoked).toEqual(missingTopic);
    await openClientRelay<ClientRelayView>(owner, topic);
    await expect(interpretations(owner, 1)).toHaveCount(1);
    await expectInterpretation(owner, topic, 1, 1, { id: C, text: body, by: byLine("Uncertainty", formerMember, 1) });

    // Topic X's statements are untouched by T's citations.
    const x = await openClientRelay<ClientRelayView>(owner, outside.x);
    expect((x.value.opinions ?? []).map(item => item.statement)).toEqual([2, 1]);
    for (const item of x.value.opinions ?? []) expect(item.interpretations).toBeUndefined();
    for (const statement of [1, 2]) await expect(clientRelay(owner).locator(`#client-statement-${statement}-interpretations-none`)).toHaveText(noInterpretation);
  } finally { await fixture.close(); }
});

test("a client opinion and a citing claim whose responses are lost are confirmed by resending their exact requests after Read again, recording each once, and a marked opinion changes the context as a client opinion", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-interpretation-lost", () => {});
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const said = { quote: `We would rather start with finance alone ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting" as const, date };
    const text = { p: `The client prefers a finance-only start ${unique}`, pCondition: `Confirm with the client PM ${unique}` };

    await goToArea(owner, "evidence");
    const a = Number((await topicLine(owner).innerText()).match(/Topic v(\d+)$/)![1]);
    await openClientRelay<ClientRelayView>(owner, topic);
    await openClientRelay<ClientRelayView>(consultant, topic);

    // The opinion commits but its response is lost.
    let lost: Lost | undefined;
    await consultant.route("**/*record_client_opinion*", async route => {
      const response = await route.fetch();
      lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const drafted = await fillClientOpinion(consultant, said);
    await drafted.getByRole("button", { name: "Record opinion", exact: true }).click();
    const status = await expectFormStatus(consultant, "client-opinion", formUnknown);
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostBody = JSON.parse(lost!.body) as { request: OpinionRequest };
    expect(Object.keys(lostBody.request).sort()).toEqual(opinionKeys);
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, quote: said.quote, speaker: said.speaker, channel: "meeting", source_time_micros: utcMidnight(date),
    });
    const lostResult = JSON.parse(lost!.text) as ClientOpinionResult;
    expect(lostResult).toMatchObject({ statement: 1 });

    // The owner's S-11 shows it live, before anything is read again.
    await expect(clientRelay(owner).locator('li#client-statement-1[data-record-kind="client_opinion"]')).toBeVisible(live);

    // The form stays open with its inputs and the unknown outcome through Read again; the same submission resends the exact retained request
    // and returns the original receipt.
    const opinionKept = async () => {
      await expect(formOpener(clientRelay(consultant), "Record a client opinion")).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-opinion")).toBeVisible();
      await expectFormStatus(consultant, "client-opinion", formUnknown);
      await expect(drafted.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(said.quote);
      await expect(drafted.getByRole("textbox", { name: "Who said it (client side)", exact: true })).toHaveValue(said.speaker);
    };
    await opinionKept();
    const reloaded = await reloadClientRelay<ClientRelayView>(consultant);
    expect((reloaded.opinions ?? []).map(item => item.statement)).toEqual([1]);
    await opinionKept();
    const posted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_opinion"));
    const confirmed = (await relaySubmit<OpinionRequest, ClientOpinionResult>(consultant, drafted, "Record a client opinion", "record_client_opinion")).result;
    expect((await posted).request().postData()).toBe(lost!.body);
    expect(Object.keys(confirmed).sort()).toEqual(opinionResultKeys);
    expect(confirmed.statement).toBe(lostResult.statement);
    await expectFormOutcome(consultant, "client-opinion", "Client opinion recorded as statement 1.");
    await expect(clientStatement(consultant, 1)).toBeFocused();
    await expect(status).toHaveCount(0);
    await expect(clientOpinions(consultant).locator(":scope > li")).toHaveCount(1);
    const repeated = await replay(consultant, lost!.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ statement: 1 });
    expect(((await reloadClientRelay<ClientRelayView>(consultant)).opinions ?? []).map(item => item.statement)).toEqual([1]);

    // On S-02 a claim citing statement 1 commits but its response is lost; the form keeps its inputs and says the outcome is unknown.
    await openEvidence(consultant, topic);
    let lostClaim: Lost | undefined;
    await consultant.route("**/*submit_workbench*", async route => {
      const response = await route.fetch();
      lostClaim = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const choice = statementChoice(1, "opinion", null, date, CONSULTANT);
    const record = await form(consultant, "Record claim");
    await record.getByLabel("Claim body", { exact: true }).fill(text.p);
    await record.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await record.getByRole("combobox", { name: "Verification state", exact: true }).selectOption(conditional);
    await record.getByLabel("Confirmation condition", { exact: true }).fill(text.pCondition);
    await statementCitations(record).getByRole("checkbox", { name: choice, exact: true }).check();
    const ownerSeesClaim = clientRelayRead<ClientRelayView>(owner, value => citedBy(value, 1).length === 1);
    await record.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(record.getByRole("alert")).toHaveText(formUnknown);
    expect(lostClaim).toBeDefined();
    expect(lostClaim!.ok, lostClaim!.text).toBe(true);
    const lostClaimBody = JSON.parse(lostClaim!.body) as { request: { action: RecordClaimAction } };
    expect(lostClaimBody.request.action.RecordClaim.interprets).toEqual([{ statement: 1, version: 1 }]);
    // The committed claim's receipt, which the browser never saw.
    const lostClaimResult: { target_id: string } = JSON.parse(lostClaim!.text);
    const P = lostClaimResult.target_id;

    // The owner's S-11 shows the interpretation live.
    await ownerSeesClaim;
    await expect(interpretations(owner, 1)).toHaveCount(1, live);
    await expectInterpretation(owner, topic, 1, 1, { id: P, text: text.p, by: byLine(conditional, CONSULTANT, 1) });

    // Reload shows the committed claim and keeps the inputs; submitting again resends the exact request and returns the same claim.
    await reloadWorkbench(consultant);
    await expect(consultant.locator(`li.claim-record#${recordAnchor("claim", P)}`)).toHaveCount(1);
    const kept = await form(consultant, "Record claim");
    await expect(kept.getByLabel("Claim body", { exact: true })).toHaveValue(text.p);
    await expect(statementCitations(kept).getByRole("checkbox", { name: choice, exact: true })).toBeChecked();
    const resent = await commitWorkbench<RecordClaimAction>(consultant, kept, "Record claim");
    expect(resent.request.postData()).toBe(lostClaim!.body);
    expect(resent.result.target_id).toBe(P);
    await expect(consultant.getByRole("heading", { name: text.p, exact: true })).toHaveCount(1);
    const ownerAfter = await reloadClientRelay<ClientRelayView>(owner);
    expect(citedBy(ownerAfter, 1).map(item => item.claim_id)).toEqual([P]);
    await expect(interpretations(owner, 1)).toHaveCount(1);

    // A marked opinion changes the existing context once, and S-09 names it a client opinion.
    await relayFromOverview(consultant, topic);
    const marked = await recordClientOpinion<OpinionRequest>(consultant, {
      quote: `Finance alone is no longer enough ${unique}.`, speaker: said.speaker, channel: "call", date, marks: [`Claim: “${text.p}” (${conditional})`],
    });
    expect(Object.keys(marked.payload.request).sort()).toEqual(markedOpinionKeys);
    expect(marked.payload.request.changes).toEqual([{ claim: { claim_id: P, version: 1 } }]);
    expect(Object.keys(marked.result).sort()).toEqual(markedOpinionResultKeys);
    expect(marked.result).toMatchObject({ statement: 2, context_topic_version: a + 1 });
    await expect(clientStatement(consultant, 2)).toHaveAttribute("data-context-change", "marked", live);
    await expect(clientStatement(consultant, 2)).toHaveAttribute("data-record-kind", "client_opinion");
    const impact = await openImpactReview<ImpactReviewRead>(consultant, topic);
    const row = impactChange(consultant, a + 1);
    await expect(row.locator(`#impact-change-v${a + 1}-causes > li`)).toHaveText(["Client statement 2 (a client opinion) changes the existing context."]);
    await expect(row.locator(`#impact-change-v${a + 1}-client-statement > p`).first()).toHaveText(clientOpinionKind);
    await expect(impactReview(consultant).locator("ol#impact-changes > li")).toHaveCount(1);
    const change = impact.value.changes.find(item => item.topic_version === a + 1);
    expect(change, impact.text).toBeDefined();
    expect(change!.client_statement).toMatchObject({ statement: 2, kind: "opinion", question: null, recorder: CONSULTANT });
    expect(Object.keys(change!.client_statement!).sort()).toEqual(impactStatementKeys);

    // A review's citation baseline belongs to its draft, not the latest
    // reflected claim. Exercise both replacement and present-empty clearing.
    await openEvidence(consultant, topic);
    for (const change of [
      { version: 2, before: [1], selected: [2], result: `Interpret the changed scope ${unique}` },
      { version: 3, before: [2], selected: [], result: `Withdraw the interpretation links ${unique}` },
    ]) {
      const review = await form(consultant.locator(`#${recordAnchor("claim", P)}`), "Review claim");
      for (const number of [1, 2]) {
        const box = statementCitations(review).getByRole("checkbox", {
          name: statementChoice(number, "opinion", null, date, CONSULTANT), exact: true,
        });
        if (change.before.includes(number)) await expect(box).toBeChecked();
        else await expect(box).not.toBeChecked();
        await box.setChecked(change.selected.includes(number));
      }
      await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
      await review.getByLabel("Review result", { exact: true }).fill(change.result);
      let lostReview: Lost | undefined;
      await consultant.route("**/*submit_workbench*", async route => {
        const response = await route.fetch();
        lostReview = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
        await route.abort("failed");
      }, { times: 1 });
      const reflectedReview = workbenchRead<WorkbenchView>(consultant, value =>
        value.claims.find(claim => claim.claim_id === P)?.version === change.version);
      const reflectedInterpretations = clientRelayRead<ClientRelayView>(owner, value =>
        [1, 2].every(number => citedBy(value, number).some(item => item.claim_id === P) === change.selected.includes(number)));
      await review.getByRole("button", { name: "Review claim", exact: true }).click();
      await expect(review.getByRole("alert")).toHaveText(formUnknown);
      expect(lostReview).toBeDefined();
      expect(lostReview!.ok, lostReview!.text).toBe(true);
      const original = JSON.parse(lostReview!.body) as { request: { action: ReviewClaimAction } };
      expect(original.request.action.ReviewClaim.version).toBe(change.version - 1);
      expect(original.request.action.ReviewClaim.interprets).toEqual(
        change.selected.map(statement => ({ statement, version: 1 })));
      const originalReceipt = JSON.parse(lostReview!.text);
      const liveClaim = (await reflectedReview).value.claims.find(claim => claim.claim_id === P)!;
      expect(liveClaim.version).toBe(change.version);
      expect(liveClaim.review_history).toHaveLength(change.version);
      expect(liveClaim.interprets ?? []).toEqual(change.selected.map(statement => ({ statement, version: 1 })));
      await reflectedInterpretations;
      await expect(review.getByRole("alert")).toHaveText(formUnknown);

      // Reload after the committed citations have arrived live must not
      // recompute Some(replacement/[]) as None or change the command identity.
      const reloadedReview = workbenchRead<WorkbenchView>(consultant, value =>
        value.claims.find(claim => claim.claim_id === P)?.version === change.version);
      await readAgainButton(consultant).click();
      await reloadedReview;
      const keptReview = await form(consultant.locator(`#${recordAnchor("claim", P)}`), "Review claim");
      await expect(keptReview.getByLabel("Review result", { exact: true })).toHaveValue(change.result);
      await expect(keptReview.getByRole("alert")).toHaveText(formUnknown);
      for (const number of [1, 2]) {
        const box = statementCitations(keptReview).getByRole("checkbox", {
          name: statementChoice(number, "opinion", null, date, CONSULTANT), exact: true,
        });
        if (change.selected.includes(number)) await expect(box).toBeChecked();
        else await expect(box).not.toBeChecked();
      }
      const confirmedReview = await commitWorkbench<ReviewClaimAction>(consultant, keptReview, "Review claim");
      expect(confirmedReview.request.postData()).toBe(lostReview!.body);
      expect(confirmedReview.result).toEqual(originalReceipt);
      const readAfterConfirm = workbenchRead<WorkbenchView>(consultant, value =>
        value.claims.find(claim => claim.claim_id === P)?.version === change.version);
      await readAgainButton(consultant).click();
      const claimAfterConfirm = (await readAfterConfirm).value.claims.find(claim => claim.claim_id === P)!;
      expect(claimAfterConfirm.version).toBe(change.version);
      expect(claimAfterConfirm.review_history).toHaveLength(change.version);
      expect(claimAfterConfirm.interprets ?? []).toEqual(change.selected.map(statement => ({ statement, version: 1 })));
    }
  } finally { await fixture.close(); }
});
