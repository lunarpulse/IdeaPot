import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, agreeOnWording, claimBox, clientAnswerFormName, clientContextBox, clientQuestion, clientRelayAt, clientRelayRead, clientStatement,
  cliLive, commandId, conflict, contextCause, contextResult, contextRowCause, decisionPanel, expectTopicVersion, duplicate, escape, events, executionItem,
  executionRequest, executionsRead, expectFormOutcome, expectFormStatus, fillClientAnswer, form, formOpener, formRegion, formUnknown, freshCommand, haltedOpen, haltedState, impactAt,
  impactChange, impactReview, live, markDocument, noLeaks, noSuchTarget, notificationKeys, notMarked, officialContent, officialize, onlyIds, openClientRelay, opened, openImpactReview,
  openOfficialView, openPreview, goToArea, openTopicAttention, poseClientQuestion, probe, readyClientRelay, readyUnderstanding, reconsiderationPanel, reconsiderationRecord,
  recordAnchor, recordClientAnswer, registerExecution, relaySubmit, reloadClientRelay, replay, run, seedTopicAccounts, setupDecisionTopic, statusLine, tooMany, topicRevoked, topicVersion,
  understanding, understandingSummary, utcDay, utcMidnight, workbench, answerKind, expectUnknownTarget, refusalCode,
} from "./support";
import type { ClientRelayResult, DecisionFixture } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type Mark = { claim: { claim_id: string; version: number } } | { invariant: { invariant_id: string; version: number } } | { decision: { wording_version: number } };
type PoseRequest = { command_id: string; topic_id: string; question: string };
type RecordRequest = {
  command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number; changes?: Mark[];
};
type ContextTarget = { kind: "claim" | "invariant" | "decision"; version: number; text: string };
type ClientAnswerRead = {
  statement: number; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string; topic_version: number; recorded_at_micros: number;
  context_change?: { topic_version: number; targets: ContextTarget[] };
};
type ClientQuestionRead = { question: number; answers: ClientAnswerRead[] } & Record<string, unknown>;
type ContextTargets = {
  claims: { claim_id: string; version: number; text: string; state: string }[];
  invariants: { invariant_id: string; version: number; text: string }[];
  decision?: { wording_version: number; text: string } | null;
};
type ClientRelayView = { schema_version: number; topic_version: number; read_at_micros: number; questions: ClientQuestionRead[]; context_targets?: ContextTargets };
type ImpactClientStatement = {
  statement: number; kind: "answer" | "opinion"; question: number | null; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string; topic_version: number;
  recorded_at_micros: number; targets: ContextTarget[];
};
type ImpactChangeRead = {
  topic_version: number; kinds: string[]; causes: string[]; reason: string | null; changed_by: string | null; my_understanding: unknown;
  claims: { claim_id: string; role: string; review: string }[]; client_statement?: ImpactClientStatement;
  decision: { wording_version: number; determined: boolean } | null;
  official: { official_version: number; reconsideration?: { reconsideration: number; opened_by_this_change: boolean } } | null;
} & Record<string, unknown>;
type ImpactReviewRead = { topic_version: number; read_at_micros: number; changes: ImpactChangeRead[] } & Record<string, unknown>;
type AttentionList = { items: { reason: string; links: { label: string; anchor: string; screen?: string }[] }[] };
type ExecutionsRead = { executions: { number: number; state: string }[] } & Record<string, unknown>;
type Lost = { request: Request; body: string; ok: boolean; text: string };

// Exact S-11, S-09, S-07 and S-02 strings (crates/web/src/i18n/en.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{client_relay,context_reason,impact}.rs).
const conditional = "Conditional assumption";
const changesLegend = "What the client's words change (optional)";
// The help names no surface code (the catalog's English is the earlier sentence without `(S-09)`).
const changesHelp = "Mark only the records the client's words change. Marking any record advances the topic context: understanding checks and decision statements stop being current, the impact review lists the change, and an official decision goes under reconsideration. Leave everything unmarked if the answer changes nothing.";
const genericReason = "Topic context changed — review your understanding again.";
const answerForm = clientAnswerFormName;
const recordKeys = ["channel", "command_id", "question", "quote", "source_time_micros", "speaker", "topic_id"];
const markedRecordKeys = ["changes", ...recordKeys].sort();
const resultKeys = ["cursor", "question", "statement"];
const markedResultKeys = ["context_topic_version", ...resultKeys].sort();
const impactStatementKeys = ["channel", "kind", "question", "quote", "recorded_at_micros", "recorder", "source_time_micros", "speaker", "statement", "targets", "topic_version"];

const claimMark = (claim_id: string, version: number): Mark => ({ claim: { claim_id, version } });
const decisionV1: Mark = { decision: { wording_version: 1 } };
const decisionBox = (wording: string) => `Decision wording v1: “${wording}”`;
const statementsOf = (view: ClientRelayView) => view.questions.flatMap(question => question.answers.map(answer => answer.statement));
/** The topic version line of the understanding record (understanding area). */
async function workbenchAt(page: Page, version: number, options?: { timeout: number }) {
  await expectTopicVersion(understanding(page), version, options);
}
/** Officializes the agreed wording from the observer's preview and waits until every member sees official version 1. */
async function officializeFirst(fixture: DecisionFixture, a: number) {
  await openPreview(fixture.pages[1]);
  const { response } = await officialize(fixture.pages[1]);
  expect(response.ok(), await response.text()).toBe(true);
  for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);
}

test("a member who is not related marks a claim and the decision in a client answer: one commit advances the topic, opens reconsideration and halts the irreversible execution, shown live and alike on S-11, S-09, S-07, S-08, the official view and attention", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { a: "", b: "", invariant: "", material: "" };
  const text = { a: "", b: "", invariant: "", material: "" };
  const fixture = await setupDecisionTopic(browser, "client-context", (directory, topic, unique) => {
    text.a = `Only the finance team uses the pilot ${unique}`;
    text.b = `The pilot may need a second team ${unique}`;
    text.invariant = `Keep every client report in the audit trail ${unique}`;
    text.material = `Observer private notes ${unique}`;
    ids.a = workbench(directory, topic, OWNER, {
      RecordClaim: { body: text.a, form: "Claim", state: conditional, evidence: [], condition: `Confirm with the client PM ${unique}`, scope: null, review_result: null },
    }).target_id;
    ids.material = workbench(directory, topic, OBSERVER, {
      RegisterMaterial: { filename: "observer-notes.md", title: text.material, body: `# ${text.material}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    ids.b = workbench(directory, topic, OBSERVER, {
      RecordClaim: { body: text.b, form: "Claim", state: "Uncertainty", evidence: [{ material_id: ids.material, version: 1 }], condition: null, scope: null, review_result: null },
    }).target_id;
    ids.invariant = workbench(directory, topic, OWNER, {
      ProposeInvariant: { statement: text.invariant, source: `Audit charter ${unique}`, applicability: `Every client report ${unique}` },
    }).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    const t = a + 1;
    await officializeFirst(fixture, a);
    // The executions are on the impact area; the consultant reaches the client relay from the overview through the navigation.
    for (const page of [owner, observer]) await goToArea(page, "impact");
    await goToArea(consultant, "overview");
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await expect(executionItem(owner, 1)).toBeVisible(live);

    // Every member's S-11 offers the same candidates: the topic's claims in record order, its invariant and the current decision wording.
    const reads = [
      await openClientRelay<ClientRelayView>(owner, topic),
      await openClientRelay<ClientRelayView>(observer, topic),
      await openClientRelay<ClientRelayView>(consultant, topic, () => goToArea(consultant, "client-relay")),
    ];
    const candidates = {
      claims: [{ claim_id: ids.a, version: 1, text: text.a, state: conditional }, { claim_id: ids.b, version: 1, text: text.b, state: "Uncertainty" }],
      invariants: [{ invariant_id: ids.invariant, version: 1, text: text.invariant }],
      decision: { wording_version: 1, text: flow.wording },
    };
    for (const read of reads) {
      expect(read.value.topic_version).toBe(a);
      expect(Object.keys(read.value.context_targets ?? {}).sort()).toEqual(["claims", "decision", "invariants"]);
      expect(read.value.context_targets).toEqual(candidates);
      onlyIds(JSON.stringify(read.value), unique, [ids.a, ids.b, ids.invariant]);
    }
    for (const read of reads.slice(1)) expect({ ...read.value, read_at_micros: 0 }).toEqual({ ...reads[0].value, read_at_micros: 0 });

    // The consultant keeps question 1 and then records their own notification stream.
    const posed = await poseClientQuestion<PoseRequest>(consultant, `Which teams use the pilot first ${unique}?`);
    expect(posed.result).toMatchObject({ question: 1, statement: null });
    for (const page of [owner, observer]) await expect(clientQuestion(page, 1)).toBeVisible(live);
    await probe(consultant);

    // The answer form offers exactly the four records, none checked; the consultant marks claim A and the decision.
    const boxes = { a: claimBox(text.a, conditional), b: claimBox(text.b, "Uncertainty"), invariant: `Invariant: “${text.invariant}” (v1)`, decision: decisionBox(flow.wording) };
    const answer = await form(clientQuestion(consultant, 1), answerForm(1));
    const changes = answer.getByRole("group", { name: changesLegend, exact: true });
    await expect(changes.locator("legend")).toHaveText(changesLegend);
    await expect(changes).toHaveAccessibleDescription(changesHelp);
    await expect(changes.getByRole("checkbox")).toHaveCount(4);
    for (const name of Object.values(boxes)) await expect(clientContextBox(changes, name)).not.toBeChecked();
    const date = utcDay(-1);
    const said = { quote: `Only finance uses it, and only from March ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting" as const, date };
    const othersSee = [owner, observer].map(page => clientRelayRead<ClientRelayView>(page, value =>
      value.questions.some(question => question.answers.some(item => item.statement === 1 && item.context_change !== undefined))));
    const recorded = await recordClientAnswer<RecordRequest>(consultant, 1, { ...said, marks: [boxes.a, boxes.decision] });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(markedRecordKeys);
    expect(recorded.payload.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, quote: said.quote, speaker: said.speaker, channel: "meeting", source_time_micros: utcMidnight(date),
      changes: [claimMark(ids.a, 1), decisionV1],
    });
    expect(Object.keys(recorded.result).sort()).toEqual(markedResultKeys);
    expect(recorded.result).toMatchObject({ question: 1, statement: 1, context_topic_version: t });
    await Promise.all(othersSee);

    // All three S-11 show live what the statement changed, at which topic version, and link to its S-09 row.
    const targets = [`Claim: “${text.a}” (v1)`, decisionBox(flow.wording)];
    const recorder = new RegExp(`^${escape(`Recorded by ${CONSULTANT} at Topic v${a} · `)}.+ UTC$`);
    for (const page of fixture.pages) {
      const statement = clientStatement(page, 1);
      await expect(statement).toHaveAttribute("data-context-change", "marked", live);
      await expect(statement.locator("#client-statement-1-kind")).toHaveText(answerKind);
      await expect(statement.locator("#client-statement-1-recorder")).toHaveText(recorder);
      await expect(statement.locator("#client-statement-1-context")).toHaveText(`Changed the existing context at Topic v${t}. Marked as changed:`);
      await expect(statement.locator("ul#client-statement-1-targets > li")).toHaveText(targets);
      const impactLink = statement.getByRole("link", { name: "Review the impact", exact: true });
      await expect(impactLink).toHaveAttribute("id", "client-statement-1-impact");
      await expect(impactLink).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
      await clientRelayAt(page, t, live);
    }
    const relayReads = [await reloadClientRelay<ClientRelayView>(owner), await reloadClientRelay<ClientRelayView>(consultant)];
    expect({ ...relayReads[0], read_at_micros: 0 }).toEqual({ ...relayReads[1], read_at_micros: 0 });
    expect(relayReads[1].questions[0].answers[0].context_change).toEqual({
      topic_version: t, targets: [{ kind: "claim", version: 1, text: text.a }, { kind: "decision", version: 1, text: flow.wording }],
    });
    for (const read of relayReads) onlyIds(JSON.stringify(read), unique, [ids.a, ids.b, ids.invariant]);
    await noLeaks(consultant, [text.material]);
    await noLeaks(owner, [text.material]);

    // The same commit notified the recorder of the client relay, the topic, the agreement and the execution, without content.
    const forTopic = async () => (await events(consultant)).filter(entry => entry.notification.topic_id === topic);
    await expect.poll(async () => {
      const seen = new Set((await forTopic()).map(entry => entry.notification.kind));
      return ["client_relay", "topic", "agreement", "execution"].every(kind => seen.has(kind));
    }, live).toBe(true);
    for (const entry of await forTopic()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
    const stream = JSON.stringify(await events(consultant));
    expect(stream).not.toContain(said.quote);
    expect(stream).not.toContain(text.a);

    // The S-11 link opens the S-09 row (a router move inside the frame, whose first visit to the impact area starts its read); every member's row
    // shows the client statement, what it marked and the reconsideration it opened.
    const sameDocument = await markDocument(consultant);
    const impacts = [await openImpactReview<ImpactReviewRead>(consultant, topic, () => clientStatement(consultant, 1).getByRole("link", { name: "Review the impact", exact: true }).click())];
    await expect(consultant).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
    await expect(impactChange(consultant, t)).toBeInViewport();
    impacts.push(await openImpactReview<ImpactReviewRead>(owner, topic), await openImpactReview<ImpactReviewRead>(observer, topic));
    for (const page of fixture.pages) {
      await impactAt(page, t);
      const row = impactChange(page, t);
      await expect(row).toHaveAttribute("data-change-kinds", "client_statement_recorded");
      await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([contextRowCause(1, 1)]);
      const block = row.locator(`#impact-change-v${t}-client-statement`);
      await expect(block.locator("p").first()).toHaveText(answerKind);
      await expect(block.locator(`blockquote#impact-change-v${t}-client-quote`)).toHaveText(said.quote);
      await expect(block.locator(`#impact-change-v${t}-client-source`)).toHaveText(`Said by ${said.speaker} · Meeting · said on ${date} UTC`);
      await expect(block.locator(`#impact-change-v${t}-client-recorder`)).toHaveText(recorder);
      await expect(block.getByRole("heading", { level: 3, name: "Marked as changed", exact: true })).toBeVisible();
      await expect(block.locator(`ul#impact-change-v${t}-client-targets > li`)).toHaveText(targets);
      const back = block.getByRole("link", { name: "Open the client statement", exact: true });
      await expect(back).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
      // Only the marked claim is affected; the unmarked claim B is not listed (after the positive line).
      const claims = row.locator(`ul#impact-change-v${t}-claims > li`);
      await expect(claims.filter({ hasText: `“${text.a}” — ${conditional}. Marked as changed by the client statement.` })).toHaveCount(1);
      await expect(claims).toHaveCount(1);
      await expect(claims).toHaveAttribute("data-claim-role", "changed_by_client_statement");
      await expect(row).not.toContainText(text.b);
      await expect(row.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
      // No one is named as the changer and no change reason is shown (after the positive row lines above).
      await expect(row.locator(`#impact-change-v${t}-by`)).toHaveCount(0);
      await expect(row.locator(`#impact-change-v${t}-reason`)).toHaveCount(0);
    }
    for (const read of impacts) {
      expect(read.value.changes).toHaveLength(1);
      const [change] = read.value.changes;
      expect(change).toMatchObject({
        topic_version: t, kinds: ["client_statement_recorded"], causes: [contextRowCause(1, 1)], changed_by: null, reason: null,
        client_statement: {
          statement: 1, kind: "answer", question: 1, quote: said.quote, speaker: said.speaker, channel: "meeting", source_time_micros: utcMidnight(date), recorder: CONSULTANT, topic_version: a,
          targets: [{ kind: "claim", version: 1, text: text.a }, { kind: "decision", version: 1, text: flow.wording }],
        },
        decision: { wording_version: 1, determined: false },
        official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: true } },
      });
      expect(Object.keys(change.client_statement!).sort()).toEqual(impactStatementKeys);
      expect(change.claims.map(claim => [claim.claim_id, claim.role])).toEqual([[ids.a, "changed_by_client_statement"]]);
      onlyIds(JSON.stringify(read.value), unique, [ids.a]);
    }
    // Every member reads the same row; only the viewer's own understanding line may differ.
    const shared = impacts.map(read => read.value.changes.map(change => ({ ...change, my_understanding: null })));
    for (const view of shared.slice(1)) expect(view).toEqual(shared[0]);

    // The S-09 link back moves to S-11 at the statement inside the same document (the frame keeps the client relay read it already started).
    await impactChange(consultant, t).getByRole("link", { name: "Open the client statement", exact: true }).click();
    await expect(consultant).toHaveURL(new RegExp(`/topics/${topic}/client-relay#client-statement-1$`));
    await readyClientRelay(consultant);
    await expect(clientStatement(consultant, 1)).toBeInViewport();
    await sameDocument();

    // The impact area: the irreversible execution is halted by reconsideration 1; the evidence and claims area: claim A keeps its state
    // (marking is not a review); the understanding area reads the new topic version.
    const lists: AttentionList[] = [];
    for (const page of fixture.pages) {
      lists.push(await openTopicAttention<AttentionList>(page, topic));
      await noSurfaceCodes(page);
      // The executions read starts on the impact area's first visit of this frame.
      const halted = executionsRead<ExecutionsRead>(page, topic, value => value.executions.find(execution => execution.number === 1)?.state === "halted");
      await goToArea(page, "impact");
      await halted;
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
      await expect(executionItem(page, 1).locator("#execution-1-state")).toHaveText(haltedState);
      await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
      await goToArea(page, "evidence");
      await expect(page.locator(`#${recordAnchor("claim", ids.a)}`).getByText(`${conditional} · Claim · Contributor: ${OWNER}`, { exact: true })).toBeVisible();
      await goToArea(page, "understanding");
      await workbenchAt(page, t);
    }

    // S-07 of both related members and the owner's S-08 give the statement as the reason, once, instead of the generic sentence.
    const cause = contextCause(1, CONSULTANT, t);
    for (const page of [owner, observer]) {
      const record = understanding(page);
      const summary = understandingSummary(page);
      await expect(summary.getByText(`Recorded for Topic v${a}; the topic is now at v${t}.`, { exact: true })).toBeVisible();
      await expect(record.getByText(cause, { exact: true })).toHaveCount(1);
      await expect(record).not.toContainText(genericReason);
    }
    await goToArea(owner, "decision");
    await expect(decisionPanel(owner).getByText(cause, { exact: true })).toHaveCount(1);
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, cause)]);

    // The owner's understanding item links to this row of S-09.
    const outdated = lists[0].items.find(item => item.reason.startsWith(`The topic changed after your understanding check at Topic v${a} (`));
    expect(outdated, JSON.stringify(lists[0])).toBeDefined();
    expect(outdated!.links).toContainEqual(expect.objectContaining({ label: "Review the impact", anchor: `impact-change-v${t}` }));

    // The official view of the member who recorded it shows reconsideration 1 opened by the statement.
    await goToArea(consultant, "decision");
    await openOfficialView(consultant);
    const view = officialContent(consultant);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
    await expect(reconsiderationRecord(view, "official", 1).locator("li[data-opened]")).toHaveText([opened(t, cause)]);

    // The observer's Only-me material behind claim B (shown above as a candidate) never reaches the other members.
    await noLeaks(consultant, [text.material]);
    await noLeaks(owner, [text.material]);
  } finally { await fixture.close(); }
});

test("an unmarked answer changes nothing, marks outside the topic's claims, invariants and decision are refused alike, a stale or different mark conflicts, and a removed recorder's retry is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { a: "", invariant: "", material: "", outsideClaim: "", ownerId: "" };
  const text = { a: "", invariant: "" };
  const fixture = await setupDecisionTopic(browser, "client-context-unmarked", (directory, topic, unique) => {
    // Another topic the consultant is a member of, with a claim the consultant can know; the accounts are the same in every seed.
    const outside = seedTopicAccounts(directory, `client-context-outside-${unique}`, {
      owner: OWNER, title: `Client context outside ${unique}`, purpose: "Keep another topic of the consultant", members: [CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the outside topic ${unique}` }],
    });
    ids.ownerId = outside.accountId(OWNER);
    ids.outsideClaim = workbench(directory, outside.topic, OWNER, {
      RecordClaim: { body: `The outside pilot is paused ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null },
    }).target_id;
    text.a = `Only the finance team uses the pilot ${unique}`;
    text.invariant = `Keep every client report in the audit trail ${unique}`;
    ids.a = workbench(directory, topic, OWNER, {
      RecordClaim: { body: text.a, form: "Claim", state: conditional, evidence: [], condition: `Confirm with the client PM ${unique}`, scope: null, review_result: null },
    }).target_id;
    ids.material = workbench(directory, topic, OBSERVER, {
      RegisterMaterial: { filename: "observer-notes.md", title: `Observer private notes ${unique}`, body: `# Observer private notes ${unique}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    ids.invariant = workbench(directory, topic, OWNER, {
      ProposeInvariant: { statement: text.invariant, source: `Audit charter ${unique}`, applicability: `Every client report ${unique}` },
    }).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    await officializeFirst(fixture, a);
    await openClientRelay<ClientRelayView>(consultant, topic);
    await probe(owner);
    const posed = await poseClientQuestion<PoseRequest>(consultant, `Does the client keep the weekly review ${unique}?`);
    expect(posed.result).toMatchObject({ question: 1, statement: null });

    // The answer form offers three records (the Only-me material is not one); none is checked and the answer is recorded as before.
    const boxes = { a: claimBox(text.a, conditional), invariant: `Invariant: “${text.invariant}” (v1)`, decision: decisionBox(flow.wording) };
    const answer = await form(clientQuestion(consultant, 1), answerForm(1));
    const changes = answer.getByRole("group", { name: changesLegend, exact: true });
    await expect(changes.getByRole("checkbox")).toHaveCount(3);
    for (const name of Object.values(boxes)) await expect(clientContextBox(changes, name)).not.toBeChecked();
    const date = utcDay(-1);
    const recorded = await recordClientAnswer<RecordRequest>(consultant, 1, { quote: `Yes, every Monday morning ${unique}.`, speaker: `Mr. Park, client lead ${unique}`, channel: "call", date });
    expect(Object.keys(recorded.payload.request).sort()).toEqual(recordKeys);
    expect(Object.keys(recorded.result).sort()).toEqual(resultKeys);
    expect(recorded.result).toMatchObject({ question: 1, statement: 1 });
    const first = clientStatement(consultant, 1);
    await expect(first.locator("#client-statement-1-context")).toHaveText(notMarked);
    await expect(first).toHaveAttribute("data-context-change", "unmarked");
    await expect(first.locator("#client-statement-1-targets")).toHaveCount(0);
    await clientRelayAt(consultant, a);

    // Nothing else changed: S-09 has no row, official version 1 stays current, the understanding area stays at Topic v{a} and the owner got client relay notifications only.
    const forTopic = async () => (await events(owner)).filter(entry => entry.notification.topic_id === topic);
    await expect.poll(async () => (await forTopic()).filter(entry => entry.notification.kind === "client_relay").length, live).toBeGreaterThanOrEqual(2);
    const impact = await openImpactReview<ImpactReviewRead>(observer, topic);
    expect(impact.value.topic_version).toBe(a);
    expect(impact.value.changes).toEqual([]);
    await expect(impactReview(observer).locator("#impact-review-empty")).toBeVisible();
    await expect(impactReview(observer).locator("ol#impact-changes > li")).toHaveCount(0);
    await goToArea(owner, "understanding");
    await workbenchAt(owner, a);
    await goToArea(owner, "decision");
    await openOfficialView(owner);
    await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    expect([...new Set((await forTopic()).map(entry => entry.notification.kind))]).toEqual(["client_relay"]);

    // Marks the server refuses write nothing: too many, the same record twice, and records that are not this topic's claims,
    // invariants or decision, which all get the same answer as an unknown id.
    const refuse = (marks: Mark[]) => replay(consultant, recorded.request, freshCommand(recorded.payload, { changes: marks }));
    const many = await refuse(Array.from({ length: 9 }, () => claimMark(randomUUID(), 1)));
    expect(many.ok).toBe(false);
    expect(refusalCode(many.text)).toEqual("TooManyClientChanges");
    const twice = await refuse([claimMark(ids.a, 1), claimMark(ids.a, 1)]);
    expect(twice.ok).toBe(false);
    expect(refusalCode(twice.text)).toEqual("DuplicateClientChange");
    const unknown = await refuse([claimMark(randomUUID(), 1)]);
    expect(unknown.ok).toBe(false);
    expect(refusalCode(unknown.text)).toEqual("UnknownClientChange");
    for (const marks of [[claimMark(ids.outsideClaim, 1)], [claimMark(ids.material, 1)], [claimMark(ids.invariant, 1)], [claimMark(ids.a, 0)]]) {
      const refused = await refuse(marks);
      expect(refused).toEqual(unknown);
      expect(refused.text).not.toContain(ids.outsideClaim);
      expect(refused.text).not.toContain(ids.material);
    }
    const untouched = await reloadClientRelay<ClientRelayView>(consultant);
    expect(untouched.topic_version).toBe(a);
    expect(statementsOf(untouched)).toEqual([1]);

    // A mark of a version that is no longer current conflicts and writes nothing; the live candidate then carries the new state.
    workbench(fixture.directory, topic, OWNER, { ReviewClaim: { claim_id: ids.a, version: 1, condition: null, state: "Uncertainty", evidence: [], result: `The client has not confirmed it yet ${unique}` } });
    const reviewed = claimBox(text.a, "Uncertainty");
    // The form is reopened on every poll in case a live re-render closed its disclosure.
    await expect.poll(async () => clientContextBox(await form(clientQuestion(consultant, 1), answerForm(1)), reviewed).count(), cliLive).toBe(1);
    const stale = await refuse([claimMark(ids.a, 1)]);
    expect(stale.ok).toBe(false);
    expect(refusalCode(stale.text)).toEqual("ContextChanged");
    const afterStale = await reloadClientRelay<ClientRelayView>(consultant);
    expect(afterStale.topic_version).toBe(a);
    expect(statementsOf(afterStale)).toEqual([1]);
    const second = await recordClientAnswer<RecordRequest>(consultant, 1, {
      quote: `Actually, the finance team may wait until April ${unique}.`, speaker: `Mr. Park, client lead ${unique}`, channel: "email", date, marks: [reviewed],
    });
    expect(second.payload.request.changes).toEqual([claimMark(ids.a, 2)]);
    expect(second.result).toMatchObject({ question: 1, statement: 2, context_topic_version: a + 1 });

    // The same command with a different mark conflicts and records no third statement.
    const differing = await replay(consultant, second.request, { request: { ...second.payload.request, changes: [claimMark(ids.a, 2), decisionV1] } });
    expect(differing.ok).toBe(false);
    expect(refusalCode(differing.text)).toEqual("ContextChanged");
    const kept = await reloadClientRelay<ClientRelayView>(consultant);
    expect(kept.topic_version).toBe(a + 1);
    expect(statementsOf(kept)).toEqual([1, 2]);

    // Replay is authorized first: once the consultant is removed, the marked answer's original request is `not found`, not its receipt.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ids.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    const revoked = await replay(consultant, second.request, second.payload);
    expect(revoked.ok).toBe(false);
    expectUnknownTarget(revoked.text);
    await openClientRelay<ClientRelayView>(owner, topic);
    const answers = clientQuestion(owner, 1).locator("ul#client-question-1-answers > li");
    await expect(answers).toHaveCount(2);
    expect(await answers.evaluateAll(items => items.map(item => item.getAttribute("data-context-change")))).toEqual(["unmarked", "marked"]);
    const final = await openImpactReview<ImpactReviewRead>(owner, topic);
    await expect(impactReview(owner).locator('ol#impact-changes > li[data-change-kinds="client_statement_recorded"]')).toHaveCount(1);
    expect(final.value.changes.filter(change => change.kinds.includes("client_statement_recorded"))).toHaveLength(1);
  } finally { await fixture.close(); }
});

test("a marked answer whose response is lost is confirmed by resending its exact request after a live update and Read again, and the topic advances once without official content", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { a: "" };
  const text = { a: "" };
  const fixture = await setupDecisionTopic(browser, "client-context-lost", (directory, topic, unique) => {
    text.a = `Only the finance team uses the pilot ${unique}`;
    ids.a = workbench(directory, topic, OWNER, {
      RecordClaim: { body: text.a, form: "Claim", state: conditional, evidence: [], condition: `Confirm with the client PM ${unique}`, scope: null, review_result: null },
    }).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    // The observer's understanding area is the topic version baseline; there is no decision, so only claim A can be marked.
    await goToArea(observer, "understanding");
    const a = await topicVersion(observer);
    const initial = await openClientRelay<ClientRelayView>(consultant, topic);
    expect(initial.value.topic_version).toBe(a);
    expect(initial.value.context_targets).toMatchObject({ claims: [{ claim_id: ids.a, version: 1, text: text.a, state: conditional }], invariants: [] });
    expect(initial.value.context_targets?.decision).toBeNull();
    const posed = await poseClientQuestion<PoseRequest>(consultant, `Which teams use the pilot first ${unique}?`);
    expect(posed.result).toMatchObject({ question: 1, statement: null });
    await openClientRelay<ClientRelayView>(owner, topic);
    await expect(clientQuestion(owner, 1)).toBeVisible();

    // The marked answer commits but its response is lost.
    let lost: Lost | undefined;
    await consultant.route("**/*record_client_answer*", async route => {
      const response = await route.fetch();
      lost = { request: route.request(), body: route.request().postData() ?? "", ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const date = utcDay(-1);
    const said = { quote: `Only finance uses it at first ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting" as const, date };
    const answer = await fillClientAnswer(consultant, 1, { ...said, marks: [claimBox(text.a, conditional)] });
    await answer.getByRole("button", { name: "Record answer", exact: true }).click();
    const status = await expectFormStatus(consultant, "client-answer-1", formUnknown);
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostBody = JSON.parse(lost!.body) as { request: RecordRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, question: 1, quote: said.quote, speaker: said.speaker, channel: "meeting", source_time_micros: utcMidnight(date),
      changes: [claimMark(ids.a, 1)],
    });
    const lostResult = JSON.parse(lost!.text) as ClientRelayResult;
    expect(lostResult).toMatchObject({ question: 1, statement: 1, context_topic_version: a + 1 });

    // The owner's S-11 and the observer's understanding area show the commit live, before anything is read again.
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-context-change", "marked", live);
    await workbenchAt(observer, a + 1, live);

    // The form stays open with its inputs and the unknown outcome, live update and Read again alike; the same submission resends the exact
    // retained request and returns the original receipt.
    const kept = async () => {
      await expect(formOpener(clientQuestion(consultant, 1), answerForm(1))).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-answer-1")).toBeVisible();
      await expectFormStatus(consultant, "client-answer-1", formUnknown);
      await expect(answer.getByRole("textbox", { name: "Client's words (verbatim)", exact: true })).toHaveValue(said.quote);
      await expect(clientContextBox(answer, claimBox(text.a, conditional))).toBeChecked();
    };
    await kept();
    const reloaded = await reloadClientRelay<ClientRelayView>(consultant);
    expect(statementsOf(reloaded)).toEqual([1]);
    await kept();
    const posted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("record_client_answer"));
    const confirmed = (await relaySubmit<RecordRequest, ClientRelayResult>(consultant, answer, answerForm(1), "record_client_answer")).result;
    expect((await posted).request().postData()).toBe(lost!.body);
    expect(confirmed).toMatchObject({ question: lostResult.question, statement: lostResult.statement, context_topic_version: lostResult.context_topic_version });
    await expectFormOutcome(consultant, "client-answer-1", contextResult(1, 1, a + 1));
    await expect(clientStatement(consultant, 1)).toBeFocused();
    await expect(status).toHaveCount(0);

    // The original request also returns its first receipt: one statement, and the topic advanced once.
    const repeated = await replay(consultant, lost!.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ question: 1, statement: 1, context_topic_version: a + 1 });
    const settled = await reloadClientRelay<ClientRelayView>(consultant);
    expect(statementsOf(settled)).toEqual([1]);
    expect(settled.topic_version).toBe(a + 1);
    await expect(clientQuestion(consultant, 1).locator("ul#client-question-1-answers > li")).toHaveCount(1);

    // S-09 has exactly the statement's row, without official content or reconsideration; the understanding area reads Topic v{a+1}, not v{a+2}.
    const impact = await openImpactReview<ImpactReviewRead>(consultant, topic);
    expect(impact.value.changes.map(change => change.topic_version)).toEqual([a + 1]);
    expect(impact.value.changes[0].official).toBeNull();
    await expect(impactReview(consultant).locator("ol#impact-changes > li")).toHaveCount(1);
    const row = impactChange(consultant, a + 1);
    await expect(row.locator(`#impact-change-v${a + 1}-causes > li`)).toHaveText([contextRowCause(1, 1)]);
    await expect(row.getByRole("heading", { name: "Official content", exact: true })).toHaveCount(0);
    await expect(row.locator('[id$="-reconsideration"]')).toHaveCount(0);
    await observer.reload();
    await readyUnderstanding(observer);
    await workbenchAt(observer, a + 1);
  } finally { await fixture.close(); }
});
