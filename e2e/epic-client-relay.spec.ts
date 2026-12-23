import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  noSurfaceCodes, acceptanceImpact, agreeOnWording, answerImpact, answerReason, attentionReasons, attentionRead, attentionText, checkUnderstanding, clientQuestion,
  clientRelay, clientRelayRead, clientReview, clientStatement, clientUnconfirmed, cliLive, commitWorkbench, containsJsonString, contextCause, contextRowCause,
  contextSummary, correctClientStatement, correctionCause, correctionResult, correctionRow, corrections, decisionPanel, expectTopicVersion, escape, events, executionItem,
  executionRequest, executions, executionsRead, form, formOpener, formRegion, goToArea, haltedClosed, haltedOpen, haltedState, impactAt, impactChange, interpretations, itemByKey, laterResult, live,
  noInterpretation, noLeaks, noRelayRecords, noResponseKind, notificationKeys, officialContent, officializeFrom, officialReview, onlyIds, openClientRelay,
  openDecision, openHeading, openImpactReview, openOfficialView, openResultPreview, openTopic, openTopicAttention, openWorkbench, opened, outcomeLabel, pastReview,
  plantedSurfaces, poseClientQuestion, probe, readAnswer, readResponse, reconsiderationPanel, recheckAction, recordClientAnswer, refusedTopicRead,
  recordClientNoResponse, recordClientOpinion, recordClientRelay, recordClientReview, recordLaterStatement, recordResultRelay, registerExecution,
  readyClientRelay, recordAnchor, relayCounts, relayHistory, relaySummary, relaySummaryCounts as counts, relaySummaryRead, relaySummaryReview as review, reloadClientRelay, reloadReflected,
  replay, resultBoundary, resultExcluded, resultRelay, reviewBinding, earlierWordings, expectFormOutcome, readAgainApplied, readyImpact,
  reviewBoundary, reviewLine, reviewNotRelayed, reviewNotRelayedSince, reviewReason, reviewRelayed, reviewStatus, routes, run, scanPolicy, seedTopicAccounts, settledTopicText, surfacesOf,
  signIn, stageKept, stageNoResponse, stageRelayed, stateDecision, statementChangedImpact, statementChanged, statementChangedReason, statementChoice,
  statementCitations, statusLine, supersedeCause, teamInterpretation, topicLine, understanding, utcDay, workbenchRead, workbenchRoot, impactReview,
  clientOpinionKind, closedByOfficial, relayedKind, answerKind, noResponse as noClientResponse, expectUnknownTarget,
} from "./support";
import { pin } from "./support";
import type { AttentionLink, DecisionFixture } from "./support";

// KF-3's five accounts: O owns the topic and is related, R is the related expert, C and M are members who are not related, X is no member.
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant", "minseo"] as const;
const [OWNER, OBSERVER, CONSULTANT, MEMBER] = handles;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD, process.env.DEMO_MINSEO_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value) || !process.env.DEMO_JIMIN_PASSWORD) {
  throw new Error("Set IDEAPOT_CLI, all three TRACER account passwords, DEMO_MINSEO_PASSWORD and DEMO_JIMIN_PASSWORD");
}

type Item = { item_key: string; topic_id: string; reason: string; impact: string; action: string; category: string; importance: string; links: AttentionLink[]; read: boolean };
type List = { items: Item[] };
type Summary = {
  questions: number; unconfirmed_questions: number; no_response_questions: number; statements: number; read_at_micros: number;
  official: null | { official_version: number; latest_client_review: null | { review: number; official_version: number; currency: unknown }; latest_client_relay: null | { result_relay: number } };
};
type PoseRequest = { command_id: string; topic_id: string; question: string };
type Statement = {
  statement: number; version: number; quote: string; superseded_by?: number; supersedes?: { statement: number };
  corrections?: { version: number; reason: string; previous: { version: number; quote: string } }[];
  interpretations?: { claim_id: string; version: number; text: string; state: string; author: string; cited_version?: number }[];
};
type Question = { question: number; status: string; answers: Statement[]; relays?: { relay: number }[]; no_responses?: { no_response: number; reason: string }[] } & Record<string, unknown>;
type LatestReview = { review: number; result_relay: number; official_version: number; outcome: string; currency: unknown };
type ClientRelayView = {
  topic_version: number; read_at_micros: number; questions: Question[]; opinions?: Statement[]; latest_client_review?: LatestReview;
  result_relays?: { result_relay: number; official_version: number; reviews?: { review: number; quote: string; official_version?: number }[] }[];
} & Record<string, unknown>;
type OfficialView = { latest_client_review?: LatestReview; latest_client_relay?: { result_relay: number } } & Record<string, unknown>;
type ImpactRead = { topic_version: number; read_at_micros: number; changes: { topic_version: number; kinds: string[] }[] } & Record<string, unknown>;
type ExecutionsRead = { executions: { number: number; state: string }[] };
type WorkbenchView = { client_statements?: { statement: number }[] } & Record<string, unknown>;
type RecordClaimAction = { RecordClaim: { interprets?: { statement: number; version: number }[] } };
type ReviewClaimAction = { ReviewClaim: { claim_id: string; version: number; interprets?: { statement: number; version: number }[] } };

// Exact S-11 / S-09 / S-02 strings (crates/web/src/{client_relay,impact,workbench,execution,agreement}.rs); the shared ones come from support.ts.
const teamQuestion = "Team question (written by the team)";
const claimInterpretation = `${teamInterpretation} of:`;
const notRelated = "Only related members can propose wording or state on this decision.";
const staleLine = (cited: number, current: number) => `This interpretation cites wording v${cited}; the statement is now at wording v${current}.`;
const correctedLine = (v: number) => `Corrected record: wording v${v} is current. Earlier wording is kept below.`;
const added = (t: number, text: string) => `Added while open — Topic v${t}: ${text}`;
const joined = "Reconsideration 1 was already open; this change was added to its causes.";
const impactHalted = (r: number, v: number) => `Halted pending judgment since reconsideration ${r} of official version ${v}.`;
const byLine = (state: string, author: string, version: number) => `${state} · Written by ${author} · claim v${version}`;
const interpretsRole = (claim: string, state: string) => `“${claim}” — ${state}. Interprets the changed client statement. Review needed.`;
const decisionBox = (wording: string) => `Decision wording v1: “${wording.replace(/\s+/g, " ")}”`;
const link = (label: string, anchor: string, screen: AttentionLink["screen"] = "client_relay"): AttentionLink => ({ label, anchor, screen });

const keys = (list: List) => list.items.map(item => item.item_key).sort();
const relayItems = (list: List) => list.items.filter(item => item.links.some(entry => entry.screen === "client_relay"));
const byReason = (list: List, reason: string) => {
  const item = list.items.find(candidate => candidate.reason === reason);
  expect(item, reason).toBeDefined();
  return item!;
};
const readAll = (pages: Page[], topic: string, accept: (list: List, index: number) => boolean = () => true) =>
  pages.map((page, index) => attentionRead<List>(page, topic, list => accept(list, index)));
const normalized = <T extends { read_at_micros: number }>(value: T): T => ({ ...value, read_at_micros: 0 });
/** Each question as [number, status, answers, relays, no responses], by question number. */
const questionRows = (view: ClientRelayView) => [...view.questions].sort((left, right) => left.question - right.question)
  .map(question => [question.question, question.status, question.answers.length, (question.relays ?? []).length, (question.no_responses ?? []).length]);
const kindsFor = async (page: Page, topic: string) => (await events(page)).filter(entry => entry.notification.topic_id === topic).map(entry => entry.notification.kind);
const presentIn = (surface: unknown, secrets: string[]) => { for (const secret of secrets) expect(containsJsonString(surface, secret), secret).toBe(true); };
const absentFrom = (surfaces: unknown[], secrets: string[]) => {
  for (const surface of surfaces) for (const secret of secrets) expect(containsJsonString(surface, secret), secret).toBe(false);
};
/** The overview's next step and attention list of `page` have loaded, and no line of them contains `reason`. */
async function attentionLacks(page: Page, reason: string) {
  await expect.poll(() => attentionText(page)).not.toContain("Loading attention items…");
  await expect.poll(() => attentionText(page)).not.toContain(reason);
}
/**
 * Runs `check` on each of the open topic's areas that hold what the single topic page used to show at once (its executions are the impact
 * area's now), and on its client relay area; ends on the decision area.
 */
async function onEveryArea(page: Page, check: () => Promise<void>) {
  for (const area of ["overview", "evidence", "understanding", "impact", "client-relay", "decision"] as const) {
    await goToArea(page, area);
    await check();
  }
}
/** A settled second tab of each page's session on the decision area of `topic`, opened before a change, with its no-navigation check. */
async function decisionTabs(pages: Page[], topic: string): Promise<{ tab: Page; stayed: () => Promise<void> }[]> {
  const tabs: { tab: Page; stayed: () => Promise<void> }[] = [];
  for (const page of pages) {
    const tab = await page.context().newPage();
    await openDecision(tab, topic);
    await settledTopicText(tab);
    tabs.push({ tab, stayed: await pin(tab) });
  }
  return tabs;
}

async function setup(browser: Browser, label: string) {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-epic-client-relay-${label}-`));
  const contexts = await Promise.all([...handles, "jimin"].map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    // The unrelated topic B is seeded first; a seed's processing approval covers only the topics it names, so neither seed changes the other topic's approval.
    const other = seedTopicAccounts(directory, `kf1-other-${label}-${unique}`, {
      owner: OWNER, title: `KF-1 other topic ${unique}`, purpose: "Keep an unrelated topic unchanged", members: [OBSERVER, CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the other topic ${unique}` }],
    });
    const main = seedTopicAccounts(directory, `kf1-${label}-${unique}`, {
      owner: OWNER, title: `KF-1 ${label} ${unique}`, purpose: "Relay the client's words without mistaking silence for acceptance", members: [OBSERVER, CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns the pilot ${unique}` }, { handle: OBSERVER, reason: `Builds the pilot ${unique}` }],
    });
    const { topic } = main;
    const accounts = [OWNER, OBSERVER, CONSULTANT].map(handle => main.accountId(handle));
    for (const [id, seeded] of [[other.topic, other], [topic, main]] as const) {
      run(["admin", "topic-member", "admit", "--topic", id, "--actor-id", seeded.accountId(OWNER), "--member-handle", MEMBER]);
    }
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const [outsider] = pages.splice(4, 1);
    const requests: Request[] = [];
    for (const [index, page] of pages.entries()) await signIn(page, handles[index], passwords[index]!);
    await signIn(outsider, "jimin", process.env.DEMO_JIMIN_PASSWORD!);
    // M's work tab first captures the unrelated topic B, then becomes the S-02 → S-11 question tab of A.
    const mtab = await contexts[3].newPage();
    const otherBefore = await otherState(mtab, other.topic);
    for (const page of pages) {
      const loaded = page.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
      await openDecision(page, topic);
      requests.push((await loaded).request());
    }
    await openWorkbench(mtab, topic);
    const ctab = await contexts[2].newPage();
    await openClientRelay<ClientRelayView>(ctab, topic);
    const global = attentionRead<List>(outsider, null, () => true);
    await outsider.goto(routes.home());
    await global;
    await probe(outsider);
    const fixture: DecisionFixture = {
      directory, unique, topic, pages, workbenchRequest: requests[0],
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
    return { fixture, unique, topic, other: other.topic, otherBefore, accounts, pages, mtab, ctab, outsider };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/**
 * The unrelated topic B as M sees it: attention keys, what the old workbench root showed (the overview's context summary, the impact area's
 * executions and the evidence and claims area), S-11 and S-09 reads, each with only its read time normalized.
 */
async function otherState(page: Page, topic: string) {
  const attention = await openTopicAttention<List>(page, topic);
  await noSurfaceCodes(page);
  const summary = await settledTopicText(page, contextSummary(page));
  await goToArea(page, "impact");
  const overview = [summary, await settledTopicText(page, executions(page))];
  await goToArea(page, "evidence");
  const text = [...overview, await settledTopicText(page, workbenchRoot(page))].join("\n");
  const relay = await openClientRelay<ClientRelayView>(page, topic);
  const impact = await openImpactReview<ImpactRead>(page, topic);
  return { attention: attention.items.map(item => `${item.item_key} ${item.reason}`).sort(), text, relay: normalized(relay.value), impact: normalized(impact.value) };
}

/**
 * The real read of `id` from `screen` as `page` gets it: status and body. S-09 and S-11 are screens of the topic frame: the topic read answers,
 * the frame's one refusal screen shows and the screens' reads never start.
 */
async function unavailable(page: Page, screen: "client-relay" | "impact", id: string): Promise<string> {
  const answer = await refusedTopicRead(page, screen === "impact" ? routes.impact(id) : routes.clientRelay(id), id);
  await expect(page.locator("section#client-questions").or(impactReview(page).locator("[data-reflected-cursor]"))).toHaveCount(0);
  return answer;
}

/** X, who is no member, heard nothing of the topic and has none of its attention items; the probe is restarted after the S-01 visit. */
async function outsiderSeesNothing(outsider: Page, topic: string) {
  expect(await kindsFor(outsider, topic)).toEqual([]);
  const global = attentionRead<List>(outsider, null, () => true);
  await outsider.goto(routes.home());
  expect((await global).list.items.filter(item => item.topic_id === topic)).toEqual([]);
  await probe(outsider);
}

test("a client question is kept, relayed, answered apart from the team's interpretation, reopens the decision, is corrected and later replaced, and the client's acceptance binds to official version 2 only", async ({ browser }) => {
  test.setTimeout(360_000);
  const env = await setup(browser, "main");
  try {
    const { fixture, unique, topic, other, otherBefore, accounts, pages, mtab, ctab, outsider } = env;
    const [owner, observer, consultant, member] = pages;
    const today = utcDay(0);
    const speaker = `Ms. Han, client PM ${unique}`;
    const text = {
      question: `Which teams does the pilot cover first ${unique}?`,
      wording: `Officialize a bounded pilot ${unique}\nOnly reversible steps ${unique}`,
      answer: `Only the finance team uses the pilot ${unique}\nThe audit team joins later ${unique}`,
      corrected: `Only the finance and audit teams use the pilot ${unique}\nThe audit team joins right away ${unique}`,
      reason: `The recorder missed the audit team ${unique}\nThe client confirmed it in the same email ${unique}`,
      opinion: `Honestly we would rather wait for the audit ${unique}`,
      claim: `The client may delay the pilot for the audit ${unique}`,
      review: `The client limits the pilot to finance and audit ${unique}`,
      accepted: `We accept the official result as written ${unique}\nThe pilot may start Monday ${unique}`,
      later: `Only the audit team starts the pilot ${unique}\nFinance joins after the audit ${unique}`,
      second: {
        ownerAnswer: `Owner understands the audit scope ${unique}`, ownerCheck: `Owner rechecked the audit scope ${unique}`,
        observerAnswer: `Observer understands the audit scope ${unique}`, observerCheck: `Observer rechecked the audit scope ${unique}`,
        ownerReason: `Owner agrees after the correction ${unique}`, observerReason: `Observer agrees after the correction ${unique}`,
      },
      third: {
        ownerAnswer: `Owner understands the later statement ${unique}`, ownerCheck: `Owner rechecked the later statement ${unique}`,
        observerAnswer: `Observer understands the later statement ${unique}`, observerCheck: `Observer rechecked the later statement ${unique}`,
        ownerReason: `Owner agrees after the later statement ${unique}`, observerReason: `Observer agrees after the later statement ${unique}`,
      },
    };
    const allowedIds = [topic];
    const idsAbsent = (surface: unknown) => {
      const json = JSON.stringify(surface);
      onlyIds(json, unique, allowedIds);
      for (const id of accounts) expect(json).not.toContain(id);
    };
    let P = "";
    let a = 0;
    let t = 0;
    let tc = 0;
    let t3 = 0;
    let pArticleBody = "";

    // 1: M keeps question 1 from the overview's client relay line; every member sees it live.
    await test.step("1: M keeps a question through the overview's client relay line; C and every overview line see it", async () => {
      for (const page of [...pages, mtab]) await goToArea(page, "overview");
      for (const page of [...pages, mtab]) {
        await expect(relaySummary(page).locator("#client-relay-link")).toHaveAttribute("href", `/topics/${topic}/client-relay`);
        await expect(relaySummary(page).getByRole("link", { name: "Open Client relay", exact: true })).toHaveCount(1);
      }
      for (const page of pages) await expect(counts(page)).toHaveText(noRelayRecords, live);
      await openClientRelay<ClientRelayView>(mtab, topic, () => relaySummary(mtab).locator("#client-relay-link").click());
      await expect(mtab).toHaveURL(new RegExp(`/topics/${topic}/client-relay$`));
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.questions === 1));
      const reads = readAll(pages, topic);
      const posed = await poseClientQuestion<PoseRequest>(mtab, text.question);
      expect(posed.result).toMatchObject({ question: 1, statement: null });
      for (const response of await Promise.all(summaries)) expect(response.value).toMatchObject({ questions: 1, unconfirmed_questions: 1, no_response_questions: 0, statements: 0 });
      for (const { list } of await Promise.all(reads)) expect(relayItems(list)).toEqual([]);
      for (const page of [ctab, mtab]) {
        const question = clientQuestion(page, 1);
        await expect(question).toBeVisible(live);
        await expect(question.locator("#client-question-1-kind")).toHaveText(teamQuestion);
        await expect(question.locator("#client-question-1-kind")).toHaveAttribute("data-record-kind", "team_question");
        await expect(question.locator("#client-question-1-text")).toHaveText(text.question);
        await expect(question.locator("#client-question-1-by")).toHaveText(new RegExp(`^Written by ${MEMBER} at Topic v\\d+ · .+ UTC$`));
        await expect(question).toHaveAttribute("data-question-status", "no_answer_recorded");
        await expect(question.locator("#client-question-1-unconfirmed")).toHaveText(clientUnconfirmed);
        await expect(question.locator("#client-question-1-stage")).toHaveText(stageKept);
      }
      for (const page of pages) {
        await expect(counts(page)).toHaveText(relayCounts(1, 1, 0, 0), live);
        await expect(review(page)).toHaveCount(0);
      }
    });

    // 2: C relays it; relaying alone neither answers nor notifies anyone.
    await test.step("2: C records the relay; the question stays unconfirmed and nobody gets a relay attention item", async () => {
      const reads = readAll(pages, topic);
      const relayed = await recordClientRelay(ctab, 1, { channel: "email", date: today });
      expect(relayed.result).toMatchObject({ question: 1, relay: 1 });
      for (const page of [ctab, mtab]) {
        await expect(clientQuestion(page, 1)).toHaveAttribute("data-question-status", "relayed", live);
        await relayHistory(page, 1);
        const relay = clientQuestion(page, 1).locator("li#client-question-relay-1");
        await expect(relay).toHaveAttribute("data-record-kind", "question_relayed");
        await expect(relay.locator("#client-question-relay-1-kind")).toHaveText(relayedKind);
        await expect(relay.locator("#client-question-relay-1-source")).toHaveText(`Relay 1: relayed by ${CONSULTANT} · Email · relayed on ${today} UTC`);
        await expect(clientQuestion(page, 1).locator("#client-question-1-unconfirmed")).toHaveText(clientUnconfirmed);
        await expect(clientQuestion(page, 1).locator("#client-question-1-stage")).toHaveText(stageRelayed);
      }
      for (const { list } of await Promise.all(reads)) expect(relayItems(list)).toEqual([]);
      for (const page of pages) await expect(counts(page)).toHaveText(relayCounts(1, 1, 0, 0));
    });

    // 3: the team agrees in the open, R officializes, R registers the irreversible execution E1.
    const flow = await agreeOnWording(fixture, "Agree", { wording: text.wording });
    a = flow.topicVersion;
    const secrets = [flow.ownerReason, flow.observerReason, flow.ownerAnswer, flow.ownerCheckReason, flow.observerAnswer, flow.observerCheckReason, ...Object.values(text.second), ...Object.values(text.third)];
    await test.step("3: O and R agree, R officializes version 1 and registers E1; M and C are told only related members state", async () => {
      for (const page of [consultant, member]) await expect(decisionPanel(page)).toContainText(notRelated);
      const result = await officializeFrom(observer, 1);
      expect(result).toBe(a);
      for (const page of pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);
      // E1 is registered on the impact area; the client relay summary stays on the overview.
      for (const page of pages) await goToArea(page, "impact");
      await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
      for (const page of pages) await expect(executionItem(page, 1)).toBeVisible(live);
      await expect(formOpener(executionItem(observer, 1), "Record progress")).toHaveAttribute("aria-expanded", "false");
      await expect(formRegion(observer, "record-progress-1")).toBeHidden();
      for (const page of pages) await goToArea(page, "overview");
      await openOfficialView(owner);
      for (const page of pages) {
        await expect(review(page)).toHaveText(reviewNotRelayed(1), live);
        await expect(review(page)).toHaveAttribute("data-client-review", "not_relayed");
      }
      await expect(officialReview(owner)).toHaveText(reviewNotRelayed(1), live);
      await expect(counts(consultant)).toHaveText(relayCounts(1, 1, 0, 0));
    });

    // 4: C records the answer and marks the decision: one commit advances the topic, reopens the decision and halts E1.
    t = a + 1;
    await test.step("4: C's marked answer: Topic +1, reconsideration 1, E1 halted; the question is no longer unconfirmed", async () => {
      await probe(owner);
      await probe(outsider);
      // Every member keeps the decision area open in a second tab from before the answer.
      const decisions = await decisionTabs(pages, topic);
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.statements === 1));
      const halted = pages.map(page => executionsRead<ExecutionsRead>(page, topic, value => value.executions.find(entry => entry.number === 1)?.state === "halted"));
      const cause = contextCause(1, CONSULTANT, t);
      const reads = readAll(pages, topic, (list, index) => index === 2 || (index === 3 ? list.items.some(item => item.reason === answerReason(CONSULTANT, 1, 1)) : list.items.some(item => item.reason === cause)));
      const mine = clientRelayRead<ClientRelayView>(ctab, value => value.questions[0].answers.length === 1);
      const recorded = await recordClientAnswer(ctab, 1, { quote: text.answer, speaker, channel: "email", date: today, marks: [decisionBox(flow.wording)] });
      expect(recorded.result).toMatchObject({ question: 1, statement: 1, context_topic_version: t });
      const authorized = await mine;
      presentIn(authorized.value, [text.answer]);
      for (const page of [ctab, mtab]) {
        const statement = clientStatement(page, 1);
        await expect(statement).toHaveAttribute("data-record-kind", "client_answer", live);
        await expect(statement.locator("#client-statement-1-kind")).toHaveText(answerKind);
        await expect(statement.locator("blockquote#client-statement-1-quote")).toHaveText(text.answer);
        await expect(statement.locator("#client-statement-1-source")).toHaveText(`Said by ${speaker} · Email · said on ${today} UTC`);
        await expect(statement.locator("#client-statement-1-recorder")).toHaveText(new RegExp(`^${escape(`Recorded by ${CONSULTANT} at Topic v${a} · `)}.+ UTC$`));
        await expect(statement.locator("#client-statement-1-context")).toHaveText(`Changed the existing context at Topic v${t}. Marked as changed:`);
      }
      // The question is confirmed by the recorded answer, not by the relay: the unconfirmed lines are gone after the positive answer line.
      await expect(clientQuestion(mtab, 1)).toHaveAttribute("data-question-status", "answer_recorded", live);
      await expect(clientQuestion(mtab, 1).locator("#client-question-1-unconfirmed")).toHaveCount(0);
      await expect(clientQuestion(mtab, 1).locator("#client-question-1-status")).toHaveCount(0);
      for (const page of pages) {
        await expect(topicLine(page)).toHaveText(new RegExp(`Topic v${t}$`), live);
        await expect(counts(page)).toHaveText(relayCounts(1, 0, 0, 1), live);
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted", live);
        await expect(page.locator("#execution-1-state")).toHaveText(haltedState);
        await expect(executionRequest(page, 1)).toHaveText(haltedOpen(t, 1, 1));
        // After the positive halted state: the assignee has no progress or completion form.
        if (page === observer) for (const name of ["Record progress", "Record completion"]) await expect(formOpener(executionItem(observer, 1), name)).toHaveCount(0);
        await goToArea(page, "overview");
      }
      await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", cliLive);
      for (const { tab, stayed } of decisions) {
        await expect(reconsiderationPanel(tab).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), live);
        await expect(reconsiderationPanel(tab).locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, cause)]);
        await stayed();
        await tab.close();
      }
      await Promise.all(halted);
      for (const response of await Promise.all(summaries)) {
        expect(response.value).toMatchObject({ questions: 1, unconfirmed_questions: 0, no_response_questions: 0, statements: 1 });
        absentFrom([response.value], [text.answer]);
        idsAbsent(response.value);
      }
      // 5: viewer-scoped attention. O and R get the context item, only M gets the answer item, C (the actor) gets neither.
      const lists = (await Promise.all(reads)).map(response => response.list);
      for (const index of [0, 1]) {
        expect(byReason(lists[index], cause)).toMatchObject({
          category: "changes_affecting_me", importance: "normal", impact: statementChangedImpact(t), action: recheckAction(t),
          links: [link("Open the client statement", "client-statement-1"), link("Review the impact", `impact-change-v${t}`, "impact")],
        });
        expect(attentionReasons(lists[index])).not.toContain(answerReason(CONSULTANT, 1, 1));
      }
      expect(byReason(lists[3], answerReason(CONSULTANT, 1, 1))).toMatchObject({
        category: "changes_affecting_me", importance: "normal", impact: answerImpact, action: readAnswer, links: [link("Open the client's answer", "client-statement-1")],
      });
      expect(attentionReasons(lists[3])).not.toContain(cause);
      for (const index of [2, 3]) expect(attentionReasons(lists[index])).not.toContain(cause);
      for (const response of await Promise.all(reads)) { absentFrom([response.list], [text.answer, ...text.answer.split("\n")]); idsAbsent(response.list); }
      // The same commit notified the allowed O of the client relay, the topic, the agreement and the execution, content-free; X heard nothing.
      await expect.poll(async () => {
        const seen = new Set(await kindsFor(owner, topic));
        return ["client_relay", "topic", "agreement", "execution"].every(kind => seen.has(kind));
      }, live).toBe(true);
      for (const entry of (await events(owner)).filter(item => item.notification.topic_id === topic)) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      absentFrom([await events(owner)], [text.answer, ...text.answer.split("\n"), flow.wording]);
      await outsiderSeesNothing(outsider, topic);
      // M's answer item opens the statement at its anchor; then M's S-02 is restored.
      const answerItem = byReason(lists[3], answerReason(CONSULTANT, 1, 1));
      const answerLink = itemByKey(member, answerItem.item_key).getByRole("link", { name: "Open the client's answer", exact: true });
      await expect(answerLink).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
      await answerLink.click();
      await expect(member).toHaveURL(new RegExp(`/topics/${topic}/client-relay#client-statement-1$`));
      await readyClientRelay(member);
      await expect(clientStatement(member, 1)).toBeInViewport();
      await openTopicAttention<List>(member, topic);
      await noSurfaceCodes(member);
      await expect(itemByKey(member, answerItem.item_key)).toBeVisible();
      await attentionLacks(consultant, answerReason(CONSULTANT, 1, 1));
      for (const page of [owner, observer]) await expect(itemByKey(page, byReason(lists[0], cause).item_key)).toBeVisible();
    });

    // 6: C records an opinion; R interprets the answer on S-02. Statement kinds stay apart.
    await test.step("6: answer, opinion and R's interpretation stay apart with their own kinds and sources", async () => {
      await goToArea(observer, "evidence");
      const candidates = workbenchRead<WorkbenchView>(observer, value => value.client_statements?.length === 2);
      const opinion = await recordClientOpinion(ctab, { quote: text.opinion, speaker, channel: "meeting", date: today });
      expect(opinion.result).toMatchObject({ statement: 2 });
      await candidates;
      const choice = statementChoice(1, "answer", 1, today, CONSULTANT);
      await expect.poll(async () => statementCitations(await form(observer, "Record claim")).getByRole("checkbox").count(), live).toBe(2);
      const record = await form(observer, "Record claim");
      await record.getByLabel("Claim body", { exact: true }).fill(text.claim);
      await record.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
      await record.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
      await statementCitations(record).getByRole("checkbox", { name: choice, exact: true }).check();
      const claim = await commitWorkbench<RecordClaimAction>(observer, record, "Record claim");
      expect(claim.payload.request.action.RecordClaim.interprets).toEqual([{ statement: 1, version: 1 }]);
      P = claim.result.target_id;
      allowedIds.push(P.toLowerCase());
      for (const page of [ctab, mtab]) {
        await expect(interpretations(page, 1)).toHaveCount(1, live);
        const item = interpretations(page, 1).first();
        await expect(item).toHaveAttribute("data-record-kind", "team_interpretation");
        await expect(item.locator("#client-statement-1-interpretation-1-label")).toHaveText(teamInterpretation);
        await expect(item.locator("#client-statement-1-interpretation-1-text")).toHaveText(text.claim);
        await expect(item.locator("#client-statement-1-interpretation-1-by")).toHaveText(byLine("Uncertainty", OBSERVER, 1));
        await expect(item.locator("a#client-statement-1-interpretation-1-claim")).toHaveText("Open claim");
        await expect(item.locator("a#client-statement-1-interpretation-1-claim")).toHaveAttribute("href", `/topics/${topic}/evidence#${recordAnchor("claim", P)}`);
        await expect(clientStatement(page, 1)).toHaveAttribute("data-record-kind", "client_answer");
        await expect(clientStatement(page, 2)).toHaveAttribute("data-record-kind", "client_opinion");
        await expect(clientStatement(page, 2).locator("#client-statement-2-kind")).toHaveText(clientOpinionKind);
        await expect(clientStatement(page, 2).locator("blockquote#client-statement-2-quote")).toHaveText(text.opinion);
        await expect(clientStatement(page, 2).locator("#client-statement-2-source")).toHaveText(`Said by ${speaker} · Meeting · said on ${today} UTC`);
        await expect(clientStatement(page, 2).locator("#client-statement-2-recorder")).toHaveText(new RegExp(`^${escape(`Recorded by ${CONSULTANT} at Topic v${t} · `)}.+ UTC$`));
        const none = clientRelay(page).locator("#client-statement-2-interpretations-none");
        await expect(none).toHaveText(noInterpretation);
        await expect(none).toHaveAttribute("data-record-kind", "no_team_interpretation");
        await expect(clientStatement(page, 1).locator("#client-statement-1-interpretations-none")).toHaveCount(0);
      }
      // On S-02 the claim is Uncertainty (a client's words are not a verified fact) and marked as the team's interpretation.
      const article = observer.locator(`li#${recordAnchor("claim", P)}`);
      await expect(article.getByText(`Uncertainty · Claim · Contributor: ${OBSERVER}`, { exact: true })).toBeVisible(live);
      await expect(article.locator(`p#${recordAnchor("claim", P)}-interpretation`)).toHaveText(claimInterpretation);
      await expect(counts(owner)).toHaveText(relayCounts(1, 0, 0, 2), live);
      pArticleBody = text.claim;
    });

    // 7: M follows the S-09 link: the row names the statement, the marked decision and the reconsideration it opened.
    await test.step("7: M follows the statement's link to the impact area; the row shows the answer, its target and the halted E1", async () => {
      const impact7 = await openImpactReview<ImpactRead>(mtab, topic, () => clientStatement(mtab, 1).getByRole("link", { name: "Review the impact", exact: true }).click());
      expect(impact7.value.changes.map(change => [change.topic_version, ...change.kinds])).toEqual([[t, "client_statement_recorded"]]);
      idsAbsent(impact7.value);
      await expect(mtab).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${t}$`));
      await impactAt(mtab, t);
      const row = impactChange(mtab, t);
      await expect(row).toBeInViewport();
      await expect(row).toHaveAttribute("data-change-kinds", "client_statement_recorded");
      await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([contextRowCause(1, 1)]);
      const block = row.locator(`#impact-change-v${t}-client-statement`);
      await expect(block.locator(`blockquote#impact-change-v${t}-client-quote`)).toHaveText(text.answer);
      await expect(block.locator(`#impact-change-v${t}-client-source`)).toHaveText(`Said by ${speaker} · Email · said on ${today} UTC`);
      await expect(block.locator(`#impact-change-v${t}-client-recorder`)).toHaveText(new RegExp(`^${escape(`Recorded by ${CONSULTANT} at Topic v${a} · `)}.+ UTC$`));
      await expect(block.locator(`ul#impact-change-v${t}-client-targets > li`)).toHaveText([decisionBox(flow.wording)]);
      await expect(row.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
      await expect(row.locator(`#impact-change-v${t}-execution-1-request`)).toHaveText(impactHalted(1, 1));
      // The link back is a router move inside the frame, which keeps the client relay read it already started.
      await block.getByRole("link", { name: "Open the client statement", exact: true }).click();
      await expect(mtab).toHaveURL(new RegExp(`/topics/${topic}/client-relay#client-statement-1$`));
      await readyClientRelay(mtab);
      await expect(clientStatement(mtab, 1)).toBeInViewport();
    });

    // 8: C corrects the transcription error; the earlier wording stays, only R is asked to review the claim.
    tc = t + 1;
    const correctionReason = correctionCause(1, CONSULTANT, 2, tc);
    let statementItemKey = "";
    await test.step("8: C's correction joins reconsideration 1; only R gets the claim item; the earlier wording and reason stay", async () => {
      // Every member keeps the decision area open in a second tab from before the correction; R, who works on the evidence area, also
      // keeps the overview open in another tab, where the attention list reads.
      const decisions = await decisionTabs(pages, topic);
      const observerOverview = await observer.context().newPage();
      await openTopic(observerOverview, topic);
      await settledTopicText(observerOverview);
      const reads = readAll([owner, observerOverview, consultant, member], topic, (list, index) => index === 0 ? list.items.some(item => item.reason === correctionReason)
        : index === 1 ? list.items.some(item => item.reason === statementChangedReason) && list.items.some(item => item.reason === correctionReason) : true);
      const mine = clientRelayRead<ClientRelayView>(ctab, value => (value.questions[0].answers[0].corrections ?? []).length === 1);
      const corrected = await correctClientStatement<{ reason: string }>(ctab, 1, { quote: text.corrected, speaker, channel: "email", date: today, reason: text.reason });
      expect(corrected.result).toMatchObject({ statement: 1, version: 2, context_topic_version: tc });
      expect(corrected.payload.request.reason).toBe(text.reason);
      await expectFormOutcome(ctab, "client-statement-1-correct", correctionResult(1, 2, tc));
      presentIn((await mine).value, [text.corrected, text.reason, text.answer]);
      for (const page of [ctab, mtab]) {
        const statement = clientStatement(page, 1);
        await expect(statement).toHaveAttribute("data-statement-version", "2", live);
        await expect(statement.locator("blockquote#client-statement-1-quote")).toHaveText(text.corrected);
        await expect(statement.locator("#client-statement-1-corrected")).toHaveText(correctedLine(2));
        await expect(statement.locator("#client-statement-1-corrected")).toHaveAttribute("data-record-kind", "corrected_client_statement");
        await expect(statement).toHaveAttribute("data-record-kind", "client_answer");
        await expect(await earlierWordings(page, 1)).toHaveCount(1);
        await expect(statement.locator("#client-statement-1-correction-2-reason")).toHaveText(`Reason: ${text.reason}`);
        await expect(statement.locator("blockquote#client-statement-1-correction-2-previous-quote")).toHaveText(text.answer);
        await expect(statement.locator("#client-statement-1-correction-2-previous-source")).toHaveText(`Said by ${speaker} · Email · said on ${today} UTC`);
        await expect(statement.locator("#client-statement-1-correction-2-by")).toHaveText(new RegExp(`^${escape(`Wording v2 replaced v1 · corrected by ${CONSULTANT} · `)}.+ UTC$`));
        await expect(statement.locator("#client-statement-1-interpretation-1-stale")).toHaveText(staleLine(1, 2));
        await expect(interpretations(page, 1).first().locator("#client-statement-1-interpretation-1-label")).toHaveText(teamInterpretation);
      }
      await expect(clientRelay(mtab).locator("#client-statement-2-kind")).toHaveText(clientOpinionKind);
      await expect(observer.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveText(statementChanged, live);
      await expect(observer.locator(`ul#${recordAnchor("claim", P)}-client-statement-changes > li > a`)).toHaveText(["Client statement 1 (now wording v2; cited v1)"]);
      // The attention lists read on the overview: take them before the pages leave it for the impact area.
      for (const page of pages) await expect(topicLine(page)).toHaveText(new RegExp(`Topic v${tc}$`), live);
      const lists = (await Promise.all(reads)).map(response => response.list);
      for (const [index, page] of pages.entries()) {
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
        const { tab, stayed } = decisions[index]!;
        await expect(reconsiderationPanel(tab).locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, contextCause(1, CONSULTANT, t)), added(tc, correctionReason)], live);
        await expect(reconsiderationPanel(tab).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));
        await stayed();
        await tab.close();
        await goToArea(page, "decision");
      }
      await observerOverview.close();
      const impactLink = link("Review the impact", `impact-change-v${tc}`, "impact");
      expect(byReason(lists[1], statementChangedReason)).toMatchObject({ impact: "Your claim may no longer be current.", action: "Review your claim.", links: [{ label: "Open your claim", anchor: `claim-${P}` }, impactLink] });
      statementItemKey = byReason(lists[1], statementChangedReason).item_key;
      for (const index of [0, 1]) {
        expect(byReason(lists[index], correctionReason)).toMatchObject({ impact: statementChangedImpact(tc), action: recheckAction(tc), links: [link("Open the client statement", "client-statement-1"), impactLink] });
        expect(attentionReasons(lists[index])).not.toContain(contextCause(1, CONSULTANT, t));
      }
      for (const index of [0, 2, 3]) expect(attentionReasons(lists[index])).not.toContain(statementChangedReason);
      expect(attentionReasons(lists[2])).not.toContain(correctionReason);
      expect(attentionReasons(lists[3])).not.toContain(correctionReason);
      for (const list of lists) { absentFrom([list], [text.corrected, text.reason, text.answer, ...text.reason.split("\n")]); idsAbsent(list); }
      // S-09: one row for the correction with both wordings, the claim to review and the reconsideration it joined. The correction's link moves to
      // the impact area, whose read this frame already started (step 7): Read again there returns the read it applies.
      await earlierWordings(mtab, 1);
      await corrections(mtab, 1).locator("a#client-statement-1-correction-2-impact").click();
      await expect(mtab).toHaveURL(new RegExp(`/topics/${topic}/impact#impact-change-v${tc}$`));
      await readyImpact(mtab);
      const impact8 = await readAgainApplied<ImpactRead>(mtab, impactReview(mtab), "read_impact_review_reflected");
      expect(impact8.value.changes.map(change => [change.topic_version, ...change.kinds])).toEqual([[tc, "client_statement_recorded"], [t, "client_statement_recorded"]]);
      idsAbsent(impact8.value);
      await impactAt(mtab, tc);
      const row = impactChange(mtab, tc);
      await expect(row).toHaveAttribute("data-change-kinds", "client_statement_recorded");
      await expect(row.locator(`#impact-change-v${tc}-causes > li`)).toHaveText([correctionRow(1, 1, 2)]);
      await expect(row.locator(`blockquote#impact-change-v${tc}-client-quote`)).toHaveText(text.corrected);
      await expect(row.locator(`blockquote#impact-change-v${tc}-client-previous-quote`)).toHaveText(text.answer);
      const claims = row.locator(`ul#impact-change-v${tc}-claims > li`);
      await expect(claims).toHaveCount(1);
      await expect(claims).toHaveAttribute("data-claim-role", "interprets_client_statement");
      await expect(claims.filter({ hasText: interpretsRole(pArticleBody, "Uncertainty") })).toHaveCount(1);
      await expect(row.locator(`#impact-change-v${tc}-official-1-reconsideration`)).toHaveText(joined);
      await expect(mtab.locator("ol#impact-reconsiderations > li")).toHaveCount(1);
      await openClientRelay<ClientRelayView>(mtab, topic);
    });

    // 9: R reviews the claim at the current wording; O and R agree again; version 2 closes the reconsideration, E1 stays halted.
    await test.step("9: R's review clears the claim item; O and R agree again and officialize version 2; E1 stays halted", async () => {
      const cleared = readAll([observer], topic, list => !list.items.some(item => item.item_key === statementItemKey));
      const choice = statementChoice(1, "answer", 1, today, CONSULTANT);
      await goToArea(observer, "evidence");
      const article = observer.locator(`li#${recordAnchor("claim", P)}`);
      const reviewForm = await form(article, "Review claim");
      await expect(statementCitations(reviewForm).getByRole("checkbox", { name: `${choice} · wording v2`, exact: true })).toBeChecked();
      await reviewForm.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
      await reviewForm.getByLabel("Review result", { exact: true }).fill(text.review);
      const reviewed = await commitWorkbench<ReviewClaimAction>(observer, reviewForm, "Review claim");
      expect(reviewed.payload.request.action.ReviewClaim).toMatchObject({ claim_id: P, version: 1, interprets: [{ statement: 1, version: 2 }] });
      await expect(observer.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveCount(0, live);
      await goToArea(observer, "overview");
      await cleared;
      await expect(itemByKey(observer, statementItemKey)).toHaveCount(0);
      await expect(interpretations(ctab, 1).first().locator("#client-statement-1-interpretation-1-by")).toHaveText(byLine("Uncertainty", OBSERVER, 2), live);
      await expect(clientStatement(ctab, 1).locator("#client-statement-1-interpretation-1-stale")).toHaveCount(0);
      await expect(clientStatement(ctab, 1).locator("blockquote#client-statement-1-quote")).toHaveText(text.corrected);
      await expect(corrections(ctab, 1)).toHaveCount(1);
      for (const page of [owner, observer]) {
        await goToArea(page, "understanding");
        await expectTopicVersion(understanding(page), tc, cliLive);
      }
      await checkUnderstanding(owner, flow.question, text.second.ownerAnswer, text.second.ownerCheck);
      await checkUnderstanding(observer, flow.question, text.second.observerAnswer, text.second.observerCheck);
      for (const page of [owner, observer]) await goToArea(page, "decision");
      await stateDecision(owner, "Agree", "RelatedMembers", text.second.ownerReason);
      await stateDecision(observer, "Agree", "Holder", text.second.observerReason);
      for (const page of pages) await expect(decisionPanel(page).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible(live);
      // Team consensus is an internal state: no client review exists and E1 is still halted while the decision is not yet officialized.
      await goToArea(observer, "impact");
      await expect(executionItem(observer, 1)).toHaveAttribute("data-execution-state", "halted");
      await goToArea(observer, "decision");
      expect(await officializeFrom(owner, 2)).toBe(tc);
      for (const page of pages) {
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, tc), live);
        await expect(page.locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2));
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
        await expect(executionRequest(page, 1)).toHaveText(haltedClosed(t, 1, 1));
        await goToArea(page, "overview");
        await expect(review(page)).toHaveText(reviewNotRelayed(2), live);
      }
      await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 2 (current)", cliLive);
    });

    // 10: C previews the exact official content and records the result relay; a relay is no acceptance.
    await test.step("10: the result relay shows only the official content and records no client response", async () => {
      const before = await Promise.all(pages.map(page => openTopicAttention<List>(page, topic)));
      await openClientRelay<ClientRelayView>(ctab, topic);
      const region = await openResultPreview(ctab);
      await expect(region.getByRole("heading", { level: 4, name: "Relay preview: official version 2", exact: true })).toBeVisible();
      await expect(region.locator("#client-result-preview-wording")).toHaveText(flow.wording);
      await expect(region.locator("#client-result-preview-conditions")).toHaveText(flow.conditions);
      await expect(region.locator("#client-result-preview-uncertainty")).toHaveText(flow.uncertainty);
      await expect(region.locator("#client-result-preview-boundary")).toHaveText(resultBoundary);
      await expect(region.locator("#client-result-preview-excluded")).toHaveText(resultExcluded);
      const previewText = await region.innerText();
      for (const absent of [OWNER, OBSERVER, CONSULTANT, MEMBER, ...secrets, "Agreed by", "Execution", `Vendor contract ${unique}`]) expect(previewText).not.toContain(absent);
      await openOfficialView(owner);
      const reads = readAll(pages, topic);
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.official?.latest_client_relay != null));
      const mineRead = clientRelayRead<ClientRelayView>(mtab, value => value.result_relays?.length === 1);
      const relay = await recordResultRelay(ctab, { channel: "email", date: today });
      expect(relay.result).toMatchObject({ result_relay: 1, official_version: 2 });
      await mineRead;
      for (const page of [ctab, mtab]) {
        const item = resultRelay(page, 1);
        await expect(item).toHaveAttribute("data-record-kind", "result_relayed", live);
        await expect(item.locator("#client-result-relay-1-kind")).toHaveText("Official result relayed to the client (recorded by the team)");
        await expect(item.locator("#client-result-relay-1-response")).toHaveText(noClientResponse);
        await expect(item.locator("#client-result-relay-1-response")).toHaveAttribute("data-record-kind", "no_client_response");
        await expect(reviewStatus(page)).toHaveText(reviewRelayed(2, today, 1), live);
        await expect(reviewStatus(page)).toHaveAttribute("data-client-review", "relayed");
      }
      for (const page of pages) {
        await expect(review(page)).toHaveText(reviewRelayed(2, today, 1), live);
        await expect(review(page)).toHaveAttribute("data-client-review", "relayed");
      }
      await expect(officialReview(owner)).toHaveText(reviewRelayed(2, today, 1), cliLive);
      await expect(clientReview(ctab, 1)).toHaveCount(0);
      for (const [index, response] of (await Promise.all(reads)).entries()) expect(keys(response.list)).toEqual(keys(before[index]));
      for (const response of await Promise.all(summaries)) {
        expect(response.value.official).toMatchObject({ official_version: 2, latest_client_review: null });
        idsAbsent(response.value);
      }
    });

    // 11: the explicit acceptance binds to official version 2 only and reaches O and R, not M, C or X.
    let acceptanceKey = "";
    const acceptReason = reviewReason("accepted", CONSULTANT, 1, 1, 2);
    await test.step("11: C records the client's explicit acceptance of official version 2; only O and R are told", async () => {
      await probe(owner);
      const reads = readAll(pages, topic, (list, index) => index === 0 || index === 1 ? list.items.some(item => item.reason === acceptReason) : true);
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.official?.latest_client_review?.review === 1));
      const mineRead = clientRelayRead<ClientRelayView>(mtab, value => value.latest_client_review?.review === 1);
      const accepted = await recordClientReview(ctab, 1, { outcome: "accepted", quote: text.accepted, speaker, channel: "meeting", date: today });
      expect(accepted.result).toMatchObject({ review: 1, result_relay: 1, official_version: 2 });
      expect(accepted.result.context_topic_version).toBeUndefined();
      const authorized = await mineRead;
      presentIn(authorized.value, [text.accepted]);
      for (const page of [ctab, mtab]) {
        const response = clientReview(page, 1);
        await expect(response).toHaveAttribute("data-review-outcome", "accepted", live);
        await expect(response.locator("#client-review-1-outcome")).toHaveText(outcomeLabel("accepted", 2));
        await expect(response.locator("#client-review-1-quote")).toHaveText(text.accepted);
        await expect(response.locator("#client-review-1-source")).toHaveText(`Said by ${speaker} · Meeting · said on ${today} UTC`);
        await expect(response.locator("#client-review-1-recorder")).toHaveText(new RegExp(`^${escape(`Recorded by ${CONSULTANT} at Topic v${tc} · `)}.+ UTC$`));
        await expect(response.locator("#client-review-1-binding")).toHaveText(reviewBinding("current", 2));
        await expect(response.locator("#client-review-1-boundary")).toHaveText(reviewBoundary(2));
        await expect(reviewStatus(page)).toHaveText(reviewLine("accepted", 2, 1, 1, today), live);
      }
      for (const page of pages) await expect(review(page)).toHaveText(reviewLine("accepted", 2, 1, 1, today), live);
      await expect(officialReview(owner)).toHaveText(reviewLine("accepted", 2, 1, 1, today), live);
      // Acceptance, team consensus and the official status are different elements; nothing else moved.
      expect(await officialReview(owner).locator("#official-current-heading, #decision-official-status").count()).toBe(0);
      await goToArea(owner, "decision");
      await expect(owner.locator("#decision-official-status")).toHaveText(statusLine(2, tc));
      await expect(topicLine(owner)).toHaveText(new RegExp(`Topic v${tc}$`));
      await goToArea(owner, "impact");
      await expect(executionItem(owner, 1)).toHaveAttribute("data-execution-state", "halted");
      await goToArea(owner, "overview");
      const lists = (await Promise.all(reads)).map(response => response.list);
      for (const index of [0, 1]) {
        expect(byReason(lists[index], acceptReason)).toMatchObject({
          category: "changes_affecting_me", importance: "normal", impact: acceptanceImpact(2), action: readResponse, links: [link("Open the client response", "client-review-1")],
        });
      }
      acceptanceKey = byReason(lists[0], acceptReason).item_key;
      for (const index of [2, 3]) expect(attentionReasons(lists[index])).not.toContain(acceptReason);
      for (const list of lists) { absentFrom([list], [text.accepted, ...text.accepted.split("\n")]); idsAbsent(list); }
      for (const response of await Promise.all(summaries)) { absentFrom([response.value], [text.accepted]); idsAbsent(response.value); }
      await expect.poll(async () => (await kindsFor(owner, topic)).includes("client_relay"), live).toBe(true);
      absentFrom([await events(owner)], [text.accepted, ...text.accepted.split("\n")]);
      await outsiderSeesNothing(outsider, topic);
      // O opens the response from attention and lands on it; the item stays until a new official version.
      const responseLink = itemByKey(owner, acceptanceKey).getByRole("link", { name: "Open the client response", exact: true });
      await expect(responseLink).toHaveAttribute("href", `/topics/${topic}/client-relay#client-review-1`);
      await responseLink.click();
      await expect(owner).toHaveURL(new RegExp(`/topics/${topic}/client-relay#client-review-1$`));
      await readyClientRelay(owner);
      await expect(clientReview(owner, 1)).toBeInViewport();
      await openTopicAttention<List>(owner, topic);
      await noSurfaceCodes(owner);
      await expect(itemByKey(owner, acceptanceKey)).toBeVisible();
      await expect(itemByKey(observer, acceptanceKey)).toBeVisible();
      for (const page of [consultant, member]) await attentionLacks(page, acceptReason);
      await openOfficialView(owner);
    });

    // 12: the client later says something different: statement 3 supersedes 1, reconsideration 2 opens on official version 2.
    t3 = tc + 1;
    await test.step("12: C records what the client said later; the context moves again and the claim needs a new review", async () => {
      const supersedeReason = supersedeCause(3, CONSULTANT, 1, t3);
      const laterAnswer = `${CONSULTANT} recorded what the client said later in answer to your question 1 as client statement 3; it supersedes client statement 1.`;
      const reads = readAll(pages, topic, (list, index) => index === 0 ? list.items.some(item => item.reason === supersedeReason)
        : index === 1 ? list.items.some(item => item.reason === statementChangedReason) && list.items.some(item => item.reason === supersedeReason)
        : index === 3 ? list.items.some(item => item.reason === laterAnswer) : true);
      await openClientRelay<ClientRelayView>(ctab, topic);
      const later = await recordLaterStatement<{ supersedes: number }>(ctab, 1, { quote: text.later, speaker, channel: "call", date: today });
      expect(later.result).toMatchObject({ statement: 3, supersedes: 1, context_topic_version: t3 });
      await expectFormOutcome(ctab, "client-statement-1-later", laterResult(3, 1, t3));
      for (const page of [ctab, mtab]) {
        await expect(clientStatement(page, 1)).toHaveAttribute("data-statement-state", "superseded", live);
        await expect(clientStatement(page, 1).locator("blockquote#client-statement-1-quote")).toHaveText(text.corrected);
        await expect(clientStatement(page, 3)).toHaveAttribute("data-record-kind", "client_answer");
        await expect(clientStatement(page, 3).locator("blockquote#client-statement-3-quote")).toHaveText(text.later);
        await expect(clientStatement(page, 3).locator("#client-statement-3-source")).toHaveText(`Said by ${speaker} · Phone or video call · said on ${today} UTC`);
      }
      // The attention lists read on the overview: take them before the pages leave it for the impact area.
      for (const page of pages) await expect(topicLine(page)).toHaveText(new RegExp(`Topic v${t3}$`), live);
      const lists = (await Promise.all(reads)).map(response => response.list);
      for (const page of pages) {
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
      }
      statementItemKey = byReason(lists[1], statementChangedReason).item_key;
      for (const index of [0, 1]) expect(byReason(lists[index], supersedeReason)).toMatchObject({ impact: statementChangedImpact(t3), action: recheckAction(t3) });
      // The acceptance item of official version 2 survives the later statement and reconsideration 2; only a new official version removes it (step 13).
      for (const index of [0, 1]) expect(keys(lists[index]), "acceptance item kept").toContain(acceptanceKey);
      // M, the question's author, is told of the later answer; C (the actor) and M get no context or claim item.
      expect(byReason(lists[3], laterAnswer)).toMatchObject({ category: "changes_affecting_me", impact: answerImpact, action: readAnswer, links: [link("Open the client's answer", "client-statement-3")] });
      for (const index of [2, 3]) for (const reason of [supersedeReason, statementChangedReason, acceptReason]) expect(attentionReasons(lists[index])).not.toContain(reason);
      expect(attentionReasons(lists[2])).not.toContain(laterAnswer);
      for (const list of lists) { absentFrom([list], [text.later, text.corrected, ...text.later.split("\n")]); idsAbsent(list); }
      for (const page of pages) {
        await goToArea(page, "decision");
        await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(2, 2), live);
      }
      await goToArea(observer, "evidence");
      await expect(observer.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveText(statementChanged, live);
      // The acceptance of official version 2 is untouched by the new reconsideration.
      await expect(reviewStatus(ctab)).toHaveText(reviewLine("accepted", 2, 1, 1, today, { r: 2, s: t3 }), live);
      await expect(clientReview(ctab, 1).locator("#client-review-1-binding")).toHaveText(reviewBinding("reconsidered_since", 2, undefined, 2, t3));
      // R reviews the claim against the new statement 3 and drops the superseded 1.
      const reviewForm = await form(observer.locator(`li#${recordAnchor("claim", P)}`), "Review claim");
      const cites = statementCitations(reviewForm);
      const superseded = cites.getByRole("checkbox", { name: `${statementChoice(1, "answer", 1, today, CONSULTANT)} · wording v2 · superseded by statement 3`, exact: true });
      await expect(superseded).toBeChecked();
      await superseded.uncheck();
      await cites.getByRole("checkbox", { name: statementChoice(3, "answer", 1, today, CONSULTANT), exact: true }).check();
      await reviewForm.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
      await reviewForm.getByLabel("Review result", { exact: true }).fill(`${text.review} (after the later statement)`);
      const reviewed = await commitWorkbench<ReviewClaimAction>(observer, reviewForm, "Review claim");
      expect(reviewed.payload.request.action.ReviewClaim.interprets).toEqual([{ statement: 3, version: 1 }]);
      await expect(observer.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveCount(0, live);
      await expect(interpretations(ctab, 3)).toHaveCount(1, live);
      await expect(interpretations(ctab, 1)).toHaveCount(0);
    });

    // 13: officialize version 3; the acceptance stays a response to version 2 and version 3 is unreviewed.
    await test.step("13: official version 3 is current and unreviewed; the acceptance stays bound to version 2", async () => {
      const gone = readAll([owner, observer], topic, list => !list.items.some(item => item.item_key === acceptanceKey));
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.official?.official_version === 3));
      for (const page of [owner, observer]) {
        await goToArea(page, "understanding");
        await expectTopicVersion(understanding(page), t3, cliLive);
      }
      await checkUnderstanding(owner, flow.question, text.third.ownerAnswer, text.third.ownerCheck);
      await checkUnderstanding(observer, flow.question, text.third.observerAnswer, text.third.observerCheck);
      for (const page of [owner, observer]) await goToArea(page, "decision");
      await stateDecision(owner, "Agree", "RelatedMembers", text.third.ownerReason);
      await stateDecision(observer, "Agree", "Holder", text.third.observerReason);
      for (const page of pages) await expect(decisionPanel(page).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible(live);
      expect(await officializeFrom(owner, 3)).toBe(t3);
      for (const page of pages) {
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(3, t3), live);
        await expect(page.locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(2, 3));
        await goToArea(page, "impact");
        await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
        await goToArea(page, "overview");
      }
      const past = `${reviewNotRelayedSince(3, 2, today, 1)} ${pastReview("accepted", 2, 1, today, 3)}`;
      for (const page of pages) {
        await expect(review(page)).toHaveText(past, live);
        await expect(review(page)).toHaveAttribute("data-client-review", "not_relayed");
        await expect(review(page)).toHaveAttribute("data-past-client-review", "accepted");
      }
      await expect(officialContent(owner).locator("#official-current-heading")).toHaveText("Official version 3 (current)", cliLive);
      await expect(officialReview(owner)).toHaveText(past, live);
      await expect(officialReview(owner)).toHaveAttribute("data-past-client-review", "accepted");
      for (const page of [ctab, mtab]) {
        await expect(reviewStatus(page)).toHaveText(past, live);
        await expect(clientReview(page, 1).locator("#client-review-1-binding")).toHaveText(reviewBinding("replaced", 2, 3));
        await expect(clientReview(page, 1).locator("#client-review-1-outcome")).toHaveText(outcomeLabel("accepted", 2));
        await expect(resultRelay(page, 1)).toHaveAttribute("data-relay-currency", "replaced");
      }
      // After the positive version 3 lines: no acceptance of version 3, and O's and R's acceptance item is gone.
      for (const surface of [await clientRelay(ctab).innerText(), await officialContent(owner).innerText(), await relaySummary(owner).innerText()]) {
        expect(surface).not.toContain("Client accepted official version 3");
        expect(surface).not.toContain("the client accepted official version 3");
      }
      await Promise.all(gone);
      for (const page of [owner, observer]) await expect(itemByKey(page, acceptanceKey)).toHaveCount(0);
      const view = await reloadClientRelay<ClientRelayView>(ctab);
      expect(view.latest_client_review).toMatchObject({ review: 1, result_relay: 1, official_version: 2, outcome: "accepted", currency: { replaced: { current_official_version: 3 } } });
      const official = await reloadReflected<OfficialView>(owner, officialContent(owner), "Reload official content", "read_official_content_reflected");
      expect(official.latest_client_review).toMatchObject({ official_version: 2, currency: { replaced: { current_official_version: 3 } } });
      for (const response of await Promise.all(summaries)) {
        expect(response.value.official).toMatchObject({ official_version: 3 });
        expect(response.value.official!.latest_client_review).toMatchObject({ review: 1, official_version: 2, currency: { replaced: { current_official_version: 3 } } });
      }
      for (const page of pages) await expect(counts(page)).toHaveText(relayCounts(1, 0, 0, 2), live);
      presentIn(view, [text.accepted, text.later, text.corrected, text.reason, flow.wording]);
      idsAbsent(view);
      idsAbsent(official);
      absentFrom([official], [text.accepted]);
      expect(view.questions[0].answers.map(answer => [answer.statement, answer.superseded_by ?? null])).toEqual([[1, 3], [3, null]]);
    });

    // 14: privacy and isolation on the final screens.
    await test.step("14: no private text or member ids on the final screens; X cannot tell the topic from a missing one; the other topic is unchanged", async () => {
      await outsiderSeesNothing(outsider, topic);
      // Positive controls first: the authors still see their own latest reasons; only then the others' absence counts.
      for (const page of [owner, observer]) await goToArea(page, "decision");
      await expect(decisionPanel(owner)).toContainText(text.third.ownerReason);
      await expect(decisionPanel(observer)).toContainText(text.third.observerReason);
      const ownerPrivate = [flow.ownerAnswer, flow.ownerCheckReason, text.second.ownerAnswer, text.second.ownerCheck, text.third.ownerAnswer, text.third.ownerCheck];
      const observerPrivate = [
        flow.observerReason, flow.observerAnswer, flow.observerCheckReason, text.second.observerReason, text.second.observerAnswer, text.second.observerCheck,
        text.third.observerReason, text.third.observerAnswer, text.third.observerCheck,
      ];
      for (const page of [consultant, member]) await onEveryArea(page, () => noLeaks(page, secrets));
      for (const page of [mtab, ctab]) await noLeaks(page, secrets);
      await onEveryArea(owner, () => noLeaks(owner, observerPrivate));
      await onEveryArea(observer, () => noLeaks(observer, ownerPrivate));
      await noLeaks(outsider, [text.answer, text.corrected, text.reason, text.accepted, text.later, flow.wording, ...secrets]);
      // The pages name the claim by its pseudonym (AD-8): of the identifiers the reads carry, only the topic's stands on a page.
      const scan = scanPolicy(unique, topic);
      const onlyAllowedIds = async (page: Page) => {
        const seen = await surfacesOf(page);
        scan(seen);
        for (const surface of Object.values(seen)) for (const id of accounts) expect(surface).not.toContain(id);
      };
      // Positive control, through the same scan: the former link address of claim P (with its identifier), planted into the markup, the tree
      // or the title of a real page, is caught.
      for (const planted of plantedSurfaces(await surfacesOf(owner), `${routes.evidence(topic)}#claim-${P}`)) expect(() => scan(planted), "positive control: the former claim link is caught").toThrow();
      for (const page of [owner, observer, consultant, member]) await onEveryArea(page, () => onlyAllowedIds(page));
      for (const page of [mtab, ctab]) await onlyAllowedIds(page);
      // The client relay summary O's reload reads stands on the overview.
      await goToArea(owner, "overview");
      // M and C open the final S-11 and read the same records apart from the read time.
      const relayReads = [await openClientRelay<ClientRelayView>(ctab, topic), await openClientRelay<ClientRelayView>(mtab, topic)];
      expect(normalized(relayReads[0].value)).toEqual(normalized(relayReads[1].value));
      const summaryRequest = owner.waitForResponse(response => response.ok() && response.url().includes("read_client_relay_summary_reflected"));
      await owner.reload();
      const request = (await summaryRequest).request();
      const body = request.postDataJSON();
      const forbidden = await replay(outsider, request, body);
      const missing = await replay(outsider, request, { ...body, topic_id: randomUUID() });
      expect(forbidden.status).toBe(missing.status);
      expect(forbidden.text.split(topic).join("")).toBe(missing.text);
      expectUnknownTarget(forbidden.text);
      absentFrom([forbidden.text], [fixture.unique]);
      const answers: string[] = [];
      for (const screen of ["client-relay", "impact"] as const) {
        const real = await unavailable(outsider, screen, topic);
        const random = await unavailable(outsider, screen, randomUUID());
        expect(real.split(topic).join("")).toBe(random.replace(/[0-9a-f-]{36}/g, ""));
        answers.push(real);
        await noLeaks(outsider, [fixture.unique, text.answer, text.corrected, flow.wording, text.accepted]);
      }
      for (const answer of answers) expect(answer).not.toContain(topic);
      // The unrelated topic B: S-02, attention, S-11 and S-09 are exactly what they were, and it has no change rows.
      expect(await otherState(mtab, other)).toEqual(otherBefore);
      expect(otherBefore.impact.changes).toEqual([]);
    });
  } finally { await env.fixture.close(); }
});

test("silence, a stale relay, a recorded no response, team agreement, officialization and a result relay never become a client answer, an acceptance or a reminder", async ({ browser }) => {
  test.setTimeout(240_000);
  const env = await setup(browser, "silence");
  try {
    const { fixture, unique, topic, other, otherBefore, accounts, pages, mtab, ctab, outsider } = env;
    const [owner, observer] = pages;
    const today = utcDay(0);
    const stale = utcDay(-400);
    const reasonText = `No reply to the old mail ${unique}\nThe client contact has not confirmed the boundary ${unique}`;
    const wording = `Officialize a bounded pilot ${unique}\nOnly reversible steps ${unique}`;
    const questions = [`Which teams does the pilot cover first ${unique}?`, `When may the pilot start ${unique}?`];
    const idsAbsent = (surface: unknown) => {
      const json = JSON.stringify(surface);
      onlyIds(json, unique, [topic]);
      for (const id of accounts) expect(json).not.toContain(id);
    };
    let baseline: { list: List }[] = [];

    await test.step("1: two questions, a 400-day-old relay of one and an explicit no response: nobody gets an attention item", async () => {
      baseline = await Promise.all(pages.map(async page => ({ list: await openTopicAttention<List>(page, topic) })));
      await openClientRelay<ClientRelayView>(mtab, topic);
      await probe(owner);
      for (const [index, question] of questions.entries()) {
        const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.questions === index + 1));
        const reads = readAll(pages, topic);
        expect((await poseClientQuestion<PoseRequest>(mtab, question)).result).toMatchObject({ question: index + 1, statement: null });
        await Promise.all(summaries);
        (await Promise.all(reads)).forEach(({ list }, at) => expect(keys(list)).toEqual(keys(baseline[at].list)));
        await expect(clientQuestion(ctab, index + 1)).toBeVisible(live);
      }
      let reads = readAll(pages, topic);
      const relayed = await recordClientRelay(ctab, 1, { channel: "email", date: stale });
      expect(relayed.result).toMatchObject({ question: 1, relay: 1 });
      await expect(clientQuestion(mtab, 1)).toHaveAttribute("data-question-status", "relayed", live);
      (await Promise.all(reads)).forEach(({ list }, at) => expect(keys(list)).toEqual(keys(baseline[at].list)));
      reads = readAll(pages, topic);
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.no_response_questions === 1));
      const silent = await recordClientNoResponse<{ relay: number }>(mtab, 1, { reason: reasonText, date: today });
      expect(silent.payload.request.relay).toBe(1);
      expect(silent.result).toMatchObject({ question: 1, no_response: 1 });
      for (const [at, response] of (await Promise.all(reads)).entries()) {
        expect(keys(response.list)).toEqual(keys(baseline[at].list));
        absentFrom([response.list], [reasonText, ...reasonText.split("\n")]);
        idsAbsent(response.list);
      }
      for (const response of await Promise.all(summaries)) {
        expect(response.value).toMatchObject({ questions: 2, unconfirmed_questions: 2, no_response_questions: 1, statements: 0, official: null });
        absentFrom([response.value], [reasonText, ...reasonText.split("\n")]);
        idsAbsent(response.value);
      }
      // The members' summaries changed (the positive fence); X heard nothing of the topic and has none of its items.
      for (const page of pages) await expect(counts(page)).toHaveText(relayCounts(2, 2, 1, 0), live);
      await expect.poll(async () => (await kindsFor(owner, topic)).includes("client_relay"), live).toBe(true);
      for (const entry of (await events(owner)).filter(item => item.notification.topic_id === topic)) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      absentFrom([await events(owner)], [reasonText, ...reasonText.split("\n"), ...questions]);
      await outsiderSeesNothing(outsider, topic);
    });

    await test.step("2: S-11 shows one recorded no response and one question never relayed; the old relay answered nothing", async () => {
      for (const page of [ctab, mtab]) {
        const first = clientQuestion(page, 1);
        await expect(first).toHaveAttribute("data-question-status", "no_response_recorded", live);
        await relayHistory(page, 1);
        await expect(first.locator("li#client-question-relay-1 #client-question-relay-1-source")).toHaveText(`Relay 1: relayed by ${CONSULTANT} · Email · relayed on ${stale} UTC`);
        await expect(first.locator("#client-question-no-response-1-kind")).toHaveText(noResponseKind);
        await expect(first.locator("#client-question-no-response-1-reason")).toHaveText(reasonText);
        await expect(first.locator("#client-question-no-response-1-source")).toHaveText(new RegExp(`^${escape(`Checked on ${today} UTC for relay 1 · recorded by ${MEMBER} at Topic v`)}\\d+ · .+ UTC$`));
        await expect(first.locator("#client-question-1-unconfirmed")).toHaveText(clientUnconfirmed);
        await expect(first.locator("#client-question-1-stage")).toHaveText(stageNoResponse);
        await expect(first.locator("li[id^='client-question-no-response-']")).toHaveCount(1);
        const second = clientQuestion(page, 2);
        await expect(second).toHaveAttribute("data-question-status", "no_answer_recorded");
        await expect(second.locator("#client-question-2-unconfirmed")).toHaveText(clientUnconfirmed);
        await expect(second.locator("#client-question-2-stage")).toHaveText(stageKept);
        await expect(second.locator("li[id^='client-question-relay-']")).toHaveCount(0);
        await expect(second.locator("li[id^='client-question-no-response-']")).toHaveCount(0);
        await expect(clientRelay(page).locator("li[id^='client-statement-']")).toHaveCount(0);
      }
      const view = await reloadClientRelay<ClientRelayView>(ctab);
      expect(questionRows(view)).toEqual([[1, "no_response_recorded", 0, 1, 1], [2, "no_answer_recorded", 0, 0, 0]]);
      expect(view.opinions).toBeUndefined();
      expect(view).not.toHaveProperty("latest_client_review");
      presentIn(view, [reasonText, ...questions]);
      idsAbsent(view);
      expect(normalized(view)).toEqual(normalized(await reloadClientRelay<ClientRelayView>(mtab)));
    });

    await test.step("3: agreement and officialization leave the history alone and create no client review", async () => {
      const flow = await agreeOnWording(fixture, "Agree", { wording });
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.official?.official_version === 1));
      expect(await officializeFrom(observer, 1)).toBe(flow.topicVersion);
      for (const page of pages) {
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, flow.topicVersion), live);
        await goToArea(page, "overview");
        await expect(review(page)).toHaveText(reviewNotRelayed(1), live);
        await expect(review(page)).toHaveAttribute("data-client-review", "not_relayed");
        await expect(counts(page)).toHaveText(relayCounts(2, 2, 1, 0));
      }
      for (const response of await Promise.all(summaries)) {
        expect(response.value.official).toMatchObject({ official_version: 1, latest_client_review: null, latest_client_relay: null });
        expect(response.value).toMatchObject({ questions: 2, unconfirmed_questions: 2, no_response_questions: 1, statements: 0 });
      }
      for (const page of [ctab, mtab]) {
        await expect(reviewStatus(page)).toHaveText(reviewNotRelayed(1), live);
        await expect(reviewStatus(page)).toHaveAttribute("data-client-review", "not_relayed");
        await expect(clientQuestion(page, 1)).toHaveAttribute("data-question-status", "no_response_recorded");
        await expect(clientQuestion(page, 1).locator("li[id^='client-question-no-response-']")).toHaveCount(1);
        await expect(clientQuestion(page, 2)).toHaveAttribute("data-question-status", "no_answer_recorded");
        await expect(clientReview(page, 1)).toHaveCount(0);
      }
      const view = await reloadClientRelay<ClientRelayView>(ctab);
      expect(view).not.toHaveProperty("latest_client_review");
      expect(questionRows(view)).toEqual([[1, "no_response_recorded", 0, 1, 1], [2, "no_answer_recorded", 0, 0, 0]]);
      await openOfficialView(owner);
      await expect(officialReview(owner)).toHaveText(reviewNotRelayed(1), live);
      await expect(officialReview(owner)).toHaveAttribute("data-client-review", "not_relayed");
      expect(await officialReview(owner).getAttribute("data-past-client-review")).toBeNull();
    });

    await test.step("4: relaying the official result records a relay and no client response; nobody gets a relay item", async () => {
      const before = await Promise.all(pages.map(page => openTopicAttention<List>(page, topic)));
      await openOfficialView(owner);
      await openClientRelay<ClientRelayView>(ctab, topic);
      await probe(owner);
      await openResultPreview(ctab);
      const reads = readAll(pages, topic);
      const summaries = pages.map(page => relaySummaryRead<Summary>(page, value => value.official?.latest_client_relay != null));
      const relay = await recordResultRelay(ctab, { channel: "email", date: today });
      expect(relay.result).toMatchObject({ result_relay: 1, official_version: 1 });
      for (const page of [ctab, mtab]) {
        await expect(resultRelay(page, 1).locator("#client-result-relay-1-response")).toHaveText(noClientResponse, live);
        await expect(resultRelay(page, 1).locator("#client-result-relay-1-response")).toHaveAttribute("data-record-kind", "no_client_response");
        await expect(reviewStatus(page)).toHaveText(reviewRelayed(1, today, 1), live);
        await expect(reviewStatus(page)).toHaveAttribute("data-client-review", "relayed");
        expect(await reviewStatus(page).getAttribute("data-past-client-review")).toBeNull();
        await expect(clientReview(page, 1)).toHaveCount(0);
      }
      for (const page of pages) {
        await expect(review(page)).toHaveText(reviewRelayed(1, today, 1), live);
        await expect(review(page)).toHaveAttribute("data-client-review", "relayed");
        expect(await review(page).getAttribute("data-past-client-review")).toBeNull();
      }
      await expect(officialReview(owner)).toHaveText(reviewRelayed(1, today, 1), cliLive);
      expect(await officialReview(owner).getAttribute("data-past-client-review")).toBeNull();
      for (const [at, response] of (await Promise.all(reads)).entries()) {
        expect(keys(response.list)).toEqual(keys(before[at]));
        expect(relayItems(response.list).map(item => item.item_key)).toEqual(relayItems(before[at]).map(item => item.item_key));
      }
      for (const response of await Promise.all(summaries)) {
        expect(response.value.official).toMatchObject({ official_version: 1, latest_client_review: null });
        expect(response.value).toMatchObject({ questions: 2, unconfirmed_questions: 2, no_response_questions: 1, statements: 0 });
      }
      const view = await reloadClientRelay<ClientRelayView>(ctab);
      expect(view).not.toHaveProperty("latest_client_review");
      expect(view.result_relays).toHaveLength(1);
      expect(view.result_relays![0].reviews).toBeUndefined();
      const official = await reloadReflected<OfficialView>(owner, officialContent(owner), "Reload official content", "read_official_content_reflected");
      expect(official).not.toHaveProperty("latest_client_review");
      expect(official.latest_client_relay).toMatchObject({ result_relay: 1 });
      await expect.poll(async () => (await kindsFor(owner, topic)).includes("client_relay"), live).toBe(true);
      await outsiderSeesNothing(outsider, topic);
      // The global S-01 list of every member holds no relay item of this topic.
      for (const page of pages) {
        const global = attentionRead<List>(page, null, () => true);
        await page.goto(routes.home());
        const { list } = await global;
        expect(relayItems(list).filter(item => item.topic_id === topic)).toEqual([]);
        absentFrom([list], [reasonText, ...reasonText.split("\n")]);
      }
    });

    await test.step("5: every member reads the same history; the other topic is unchanged; the final state is no answer and no acceptance", async () => {
      const reads = [];
      for (const page of [owner, observer, ctab, mtab]) reads.push(await openClientRelay<ClientRelayView>(page, topic));
      for (const read of reads.slice(1)) expect(normalized(read.value)).toEqual(normalized(reads[0].value));
      presentIn(reads[0].value, [reasonText, ...questions]);
      const [final] = reads;
      expect(questionRows(final.value)).toEqual([[1, "no_response_recorded", 0, 1, 1], [2, "no_answer_recorded", 0, 0, 0]]);
      expect(final.value).not.toHaveProperty("latest_client_review");
      expect(final.value.opinions).toBeUndefined();
      for (const read of reads) idsAbsent(read.value);
      for (const page of [owner, observer]) {
        await expect(clientQuestion(page, 2)).toHaveAttribute("data-question-status", "no_answer_recorded");
        await expect(clientQuestion(page, 1)).toHaveAttribute("data-question-status", "no_response_recorded");
        await expect(clientReview(page, 1)).toHaveCount(0);
      }
      expect(await otherState(mtab, other)).toEqual(otherBefore);
      expect(otherBefore.impact.changes).toEqual([]);
    });
  } finally { await env.fixture.close(); }
});
