import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Request } from "@playwright/test";
import {
  noSurfaceCodes, agreeOnWording, alreadySuperseded, checkUnderstanding, claimBox, clientQuestion, clientRelay, clientRelayAt, clientRelayRead,
  clientStatement, cliLive, commandId, commitWorkbench, conflict, correctClientStatement, correctionCause, correctionResult, correctionRow, corrections, countPosts,
  decisionPanel, disclosureText, earlierWordings, earlierWordingsOf, escape, events, executionItem, executionsRead, expectFieldProblems, expectFormOutcome, expectFormStatus,
  fillClientCorrection, fillLaterStatement, form, formOpener, formRegion, formUnknown, freshCommand, goToArea, impactAt, impactChange, impactReview, interpretations, isOpen, laterResult, live,
  noLeaks, noSuchClientStatement, notSubmitted, nothingToCorrect, notificationKeys, notRecorder, officialize, onlyIds, openClientRelay, opened, openImpactReview, openPreview,
  openTopic, openTopicAttention, openUnderstanding, poseClientQuestion, probe, readyDecision, readyUnderstanding, reasonControl, reconsiderationPanel, recordClientAnswer,
  recordAnchor, recordClientOpinion, recordLaterStatement, registerExecution, relaySubmit, reloadClientRelay, reloadWorkbench, replay, run, loseNextResponse as loseNext, seedTopicAccounts,
  setupDecisionTopic, statementChanged, statementChangedReason, statementChoice, statementCitations, statusLine, submitTo, supersedeCause, supersedeRow, topicLine, topicRevoked,
  topicVersion, understanding, understandingSummary, utcDay, utcMidnight, uuid, workbench, workbenchRead, laterForm, refusalCode, expectUnknownTarget,
} from "./support";
import type { ClientCorrectionResult, ClientSupersessionResult } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const [OWNER, OBSERVER, CONSULTANT] = handles;

type Citation = { statement: number; version: number };
type PoseRequest = { command_id: string; topic_id: string; question: string };
type AnswerRequest = { command_id: string; topic_id: string; question: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type CorrectRequest = {
  command_id: string; topic_id: string; statement: number; version: number; quote: string; speaker: string; channel: string; source_time_micros: number; reason: string;
};
type SupersedeRequest = {
  command_id: string; topic_id: string; supersedes: number; quote: string; speaker: string; channel: string; source_time_micros: number; changes?: unknown[];
};
type RecordClaimAction = {
  RecordClaim: { body: string; form: string; state: string; evidence: unknown[]; condition: string | null; scope: string | null; review_result: string | null; interprets?: Citation[] };
};
type ReviewClaimAction = {
  ReviewClaim: { claim_id: string; version: number; condition: string | null; state: string; evidence: unknown[]; result: string; interprets?: Citation[] };
};
type Wording = { version: number; quote: string; speaker: string; channel: string; source_time_micros: number };
type CorrectionRead = { version: number; reason: string; corrected_by: string; corrected_at_micros: number; context_topic_version?: number; previous: Wording };
type Interpretation = { claim_id: string; version: number; text: string; state: string; author: string; cited_version?: number };
type StatementRead = {
  statement: number; quote: string; speaker: string; channel: string; source_time_micros: number; recorder: string; topic_version: number; recorded_at_micros: number;
  context_change?: unknown; interpretations?: Interpretation[]; corrections?: CorrectionRead[]; superseded_by?: number;
  supersedes?: { statement: number; context_topic_version?: number };
} & Record<string, unknown>;
type ClientRelayView = {
  schema_version: number; topic_version: number; read_at_micros: number;
  questions: ({ question: number; answers: StatementRead[] } & Record<string, unknown>)[];
  opinions?: StatementRead[];
} & Record<string, unknown>;
type Candidate = { statement: number; version: number; kind: "answer" | "opinion"; question: number | null; recorder: string; source_time_micros: number; superseded_by?: number };
type ClaimRead = { claim_id: string; version: number; body: string; state: string; interprets?: Citation[] } & Record<string, unknown>;
type WorkbenchView = { claims: ClaimRead[]; client_statements?: Candidate[] } & Record<string, unknown>;
type ImpactChangeRead = {
  topic_version: number; kinds: string[]; causes: string[];
  claims: { claim_id: string; role: string; review: string }[];
  client_statement?: { statement: number; kind: string; question: number | null; quote: string; targets: unknown[]; revision?: unknown } & Record<string, unknown>;
  official: { official_version: number; reconsideration?: { reconsideration: number; opened_by_this_change: boolean } } | null;
} & Record<string, unknown>;
type ImpactReviewRead = { topic_version: number; changes: ImpactChangeRead[] } & Record<string, unknown>;
type AttentionItem = { reason: string; impact: string; action: string; links: { label: string; anchor: string; screen?: string }[] };
type AttentionList = { items: AttentionItem[] };
type ExecutionsRead = { executions: { number: number; state: string }[] } & Record<string, unknown>;

// Exact S-11, S-02 and S-09 strings (crates/web/src/i18n/en.rs, crates/web/src/workbench.rs, crates/domain/src/client_relay.rs,
// crates/application/src/services/{client_relay,context_reason,impact,attention/items}.rs).
const conditional = "Conditional assumption";
const correctForm = "Correct this record";
const quoteBox = "Client's words (verbatim)";
const speakerBox = "Who said it (client side)";
const dateBox = "Said on (UTC date)";
const reasonBox = "Reason for the correction";
const quoteControl = "Remove control characters from the client's words.";
const correctedLine = (v: number) => `Corrected record: wording v${v} is current. Earlier wording is kept below.`;
const supersededLine = (n: number) => `Superseded: the client later said something different (statement ${n}). This record is kept as what the client said earlier.`;
const supersedesLine = (n: number) => `Supersedes statement ${n}: the client later said this instead.`;
const staleLine = (cited: number, current: number) => `This interpretation cites wording v${cited}; the statement is now at wording v${current}.`;
const correctHelp = (recorder: string) => `Correct a transcription error: what was written down differs from what the client said. Only the member who recorded it (${recorder}) can correct it. The earlier wording stays visible as a past version. If the client later said something different, use "Record what the client said later" instead.`;
const laterHelp = (s: number) => `Record what the client said later that differs from statement ${s}. It becomes a new client statement that supersedes statement ${s}; statement ${s} stays visible as what the client said earlier. Any topic member can record it.`;
const interpretsRole = (claim: string, state: string) => `“${claim}” — ${state}. Interprets the changed client statement. Review needed.`;
const correctKeys = ["channel", "command_id", "quote", "reason", "source_time_micros", "speaker", "statement", "topic_id", "version"];
const supersedeKeys = ["channel", "command_id", "quote", "source_time_micros", "speaker", "supersedes", "topic_id"];
const correctionResultKeys = ["cursor", "statement", "version"];
const advancedCorrectionResultKeys = ["context_topic_version", ...correctionResultKeys].sort();
const supersessionResultKeys = ["cursor", "statement", "supersedes"];
const advancedSupersessionResultKeys = ["context_topic_version", ...supersessionResultKeys].sort();
const correctionKeys = ["context_topic_version", "corrected_at_micros", "corrected_by", "previous", "reason", "version"];
const wordingKeys = ["channel", "quote", "source_time_micros", "speaker", "version"];

/** Every client statement of an S-11 read: the answers under their questions, then the opinions. */
const statements = (view: ClientRelayView): StatementRead[] => [...view.questions.flatMap(question => question.answers), ...(view.opinions ?? [])];
const statementOf = (view: ClientRelayView, statement: number) => statements(view).find(item => item.statement === statement);
const numbersOf = (view: ClientRelayView) => statements(view).map(item => item.statement).sort((left, right) => left - right);
/** The `claim_review_needed` item of `claim` whose reason is a corrected or superseded client statement. */
const changedItem = (list: AttentionList, claim: string) =>
  list.items.find(item => item.reason === statementChangedReason && item.links.some(link => link.anchor === `claim-${claim}`));

test("the recorder corrects a client answer two interpretations cite: one commit advances the topic, opens reconsideration and halts the irreversible execution, every S-11 keeps the earlier wording, only the claim authors are asked to review, and only the recorder may correct", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-correction", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const text = {
      question: `Which teams use the pilot first ${unique}?`,
      w1: `Only the finance team uses it at first ${unique}.`,
      w2: `Only the finance and audit teams use it at first ${unique}.`,
      reason: `The recorder missed the audit team in the client's email ${unique}`,
      speaker: `Ms. Han, client PM ${unique}`,
      p: `The client limits the pilot to finance ${unique}`,
      pCondition: `Confirm with the client PM ${unique}`,
      q: `The client may widen the pilot later ${unique}`,
      review: `The audit team is in scope after all ${unique}`,
      ownerAttempt: `Owner's guess of what the client meant ${unique}`,
    };

    // Official version 1 at Topic v{a} with an irreversible execution assigned to the observer.
    const flow = await agreeOnWording(fixture, "Agree");
    const a = flow.topicVersion;
    const t = a + 1;
    await openPreview(observer);
    const { response: officialized } = await officialize(observer);
    expect(officialized.ok(), await officialized.text()).toBe(true);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, a), live);
    // Executions are on the impact area.
    await goToArea(observer, "impact");
    await registerExecution(observer, { name: `Vendor contract ${unique}`, description: `Sign the pilot vendor contract ${unique}`, assignee: OBSERVER, reversibility: "irreversible" });
    await goToArea(owner, "impact");
    await expect(executionItem(owner, 1)).toBeVisible(live);
    const versionLine = await topicLine(owner).innerText();
    expect(versionLine).toMatch(new RegExp(`Topic v${a}$`));

    // The consultant reaches S-11 from the overview through the navigation, keeps question 1 and records the client's answer (statement 1, unmarked).
    await goToArea(consultant, "overview");
    await openClientRelay<ClientRelayView>(consultant, topic, () => goToArea(consultant, "client-relay"));
    const posed = await poseClientQuestion<PoseRequest>(consultant, text.question);
    expect(posed.result).toMatchObject({ question: 1, statement: null });
    const answered = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: text.w1, speaker: text.speaker, channel: "email", date });
    expect(answered.result).toMatchObject({ question: 1, statement: 1 });

    // The owner records P and the observer Q, both interpreting statement 1 at wording v1; the topic version does not move.
    const choice = statementChoice(1, "answer", 1, date, CONSULTANT);
    const claimIds: string[] = [];
    for (const [page, body, state] of [[owner, text.p, conditional], [observer, text.q, "Uncertainty"]] as const) {
      await goToArea(page, "evidence");
      // The form is reopened on every poll in case a live re-render closed its disclosure.
      await expect.poll(async () => statementCitations(await form(page, "Record claim")).getByRole("checkbox").count(), live).toBe(1);
      const record = await form(page, "Record claim");
      await record.getByLabel("Claim body", { exact: true }).fill(body);
      await record.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
      await record.getByRole("combobox", { name: "Verification state", exact: true }).selectOption(state);
      if (state === conditional) await record.getByLabel("Confirmation condition", { exact: true }).fill(text.pCondition);
      await statementCitations(record).getByRole("checkbox", { name: choice, exact: true }).check();
      const recorded = await commitWorkbench<RecordClaimAction>(page, record, "Record claim");
      expect(recorded.payload.request.action.RecordClaim.interprets).toEqual([{ statement: 1, version: 1 }]);
      claimIds.push(recorded.result.target_id);
    }
    const [P, Q] = claimIds;
    await expect(topicLine(owner)).toHaveText(versionLine);

    // The owner did not record statement 1: its correction opener says why beside it (the server's own sentence), does not open and sends
    // nothing; the recorder's opener (below) opens.
    await openClientRelay<ClientRelayView>(owner, topic);
    await openClientRelay<ClientRelayView>(observer, topic);
    const ownerCorrects = countPosts(owner, "correct_client_statement");
    const blocked = formOpener(clientStatement(owner, 1), correctForm);
    await expect(blocked).toHaveCount(1);
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription(notRecorder);
    await expect(clientStatement(owner, 1).getByText(notRecorder, { exact: true })).toBeVisible();
    await blocked.click({ force: true });
    await expect(blocked).toHaveAttribute("aria-expanded", "false");
    await expect(formRegion(owner, "client-statement-1-correct")).toBeHidden();
    expect(ownerCorrects()).toBe(0);
    const unchanged = await reloadClientRelay<ClientRelayView>(owner);
    expect(statementOf(unchanged, 1)?.quote).toBe(text.w1);
    expect(statementOf(unchanged, 1)?.corrections).toBeUndefined();
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-statement-version", "1");
    await expect(clientStatement(owner, 1).locator("#client-statement-1-corrected")).toHaveCount(0);
    await clientRelayAt(owner, a);

    // The recorder's form names the recorder; the recorder corrects statement 1 at wording v1 with a reason, while every page records its own
    // notifications.
    for (const page of fixture.pages) await probe(page);
    const othersSee = [owner, observer].map(page => clientRelayRead<ClientRelayView>(page, value => (statementOf(value, 1)?.corrections ?? []).length === 1));
    const correcting = await fillClientCorrection(consultant, 1, { quote: text.w2, speaker: text.speaker, channel: "email", date, reason: text.reason });
    await expect(formRegion(consultant, "client-statement-1-correct").locator("#client-statement-1-correct-note")).toHaveText(correctHelp(CONSULTANT));
    const corrected = await relaySubmit<CorrectRequest, ClientCorrectionResult>(consultant, correcting, correctForm, "correct_client_statement");
    expect(Object.keys(corrected.payload.request).sort()).toEqual(correctKeys);
    expect(corrected.payload.request).toEqual({
      command_id: commandId, topic_id: topic, statement: 1, version: 1, quote: text.w2, speaker: text.speaker, channel: "email", source_time_micros: utcMidnight(date),
      reason: text.reason,
    });
    expect(Object.keys(corrected.result).sort()).toEqual(advancedCorrectionResultKeys);
    expect(corrected.result).toMatchObject({ statement: 1, version: 2, context_topic_version: t });
    await expectFormOutcome(consultant, "client-statement-1-correct", correctionResult(1, 2, t));
    await expect(clientStatement(consultant, 1)).toBeFocused();
    await Promise.all(othersSee);
    // The server stays the authority: the owner's own correction request is refused in the server's words, without an identifier.
    const forged = await replay(owner, corrected.request, freshCommand(corrected.payload, { version: 2, quote: text.ownerAttempt, reason: `Owner thinks it reads better ${unique}` }));
    expect(forged.ok).toBe(false);
    expect(refusalCode(forged.text)).toEqual("NotStatementRecorder");
    expect(forged.text).not.toMatch(uuid);

    // Every S-11 shows live the current wording v2 and the corrected marker; the earlier wording with its reason and corrector is on demand.
    const correctedBy = new RegExp(`^${escape(`Wording v2 replaced v1 · corrected by ${CONSULTANT} · `)}.+ UTC$`);
    for (const page of fixture.pages) {
      const statement = clientStatement(page, 1);
      await expect(statement).toHaveAttribute("data-statement-version", "2", live);
      await expect(statement).toHaveAttribute("data-statement-state", "current");
      await expect(statement.locator("blockquote#client-statement-1-quote")).toHaveText(text.w2);
      const marker = statement.locator("#client-statement-1-corrected");
      await expect(marker).toHaveText(correctedLine(2));
      await expect(marker).toHaveAttribute("data-record-kind", "corrected_client_statement");
      const earlier = earlierWordingsOf(page, 1);
      await expect(disclosureText(earlier)).toHaveText("Earlier wordings (1)");
      expect(await isOpen(earlier)).toBe(false);
      await expect(corrections(page, 1)).toBeHidden();
      const items = await earlierWordings(page, 1);
      await expect(statement.locator("h5#client-statement-1-corrections-heading")).toHaveText("Corrections");
      await expect(items).toHaveCount(1);
      await expect(items).toHaveAttribute("id", "client-statement-1-correction-2");
      await expect(items.locator("#client-statement-1-correction-2-by")).toHaveText(correctedBy);
      await expect(items.locator("#client-statement-1-correction-2-reason")).toHaveText(`Reason: ${text.reason}`);
      await expect(items.locator("blockquote#client-statement-1-correction-2-previous-quote")).toHaveText(text.w1);
      await expect(items.locator("#client-statement-1-correction-2-previous-source")).toHaveText(`Said by ${text.speaker} · Email · said on ${date} UTC`);
      await expect(items.locator("#client-statement-1-correction-2-context")).toHaveText(`This correction advanced the existing context at Topic v${t}.`);
      await expect(items.locator("a#client-statement-1-correction-2-impact")).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t}`);
      // Both interpretations still cite wording v1 and say so.
      await expect(interpretations(page, 1)).toHaveCount(2);
      for (const index of [1, 2]) await expect(clientRelay(page).locator(`#client-statement-1-interpretation-${index}-stale`)).toHaveText(staleLine(1, 2));
      await clientRelayAt(page, t, live);
    }
    const reads = [await reloadClientRelay<ClientRelayView>(owner), await reloadClientRelay<ClientRelayView>(observer), await reloadClientRelay<ClientRelayView>(consultant)];
    for (const read of reads.slice(1)) expect({ ...read, read_at_micros: 0 }).toEqual({ ...reads[0], read_at_micros: 0 });
    const correctedRead = statementOf(reads[0], 1)!;
    expect(correctedRead).toMatchObject({ statement: 1, quote: text.w2, speaker: text.speaker, channel: "email", source_time_micros: utcMidnight(date), recorder: CONSULTANT });
    expect(correctedRead.corrections).toEqual([{
      version: 2, reason: text.reason, corrected_by: CONSULTANT, corrected_at_micros: expect.any(Number), context_topic_version: t,
      previous: { version: 1, quote: text.w1, speaker: text.speaker, channel: "email", source_time_micros: utcMidnight(date) },
    }]);
    expect(Object.keys(correctedRead.corrections![0]).sort()).toEqual(correctionKeys);
    expect(Object.keys(correctedRead.corrections![0].previous).sort()).toEqual(wordingKeys);
    expect(correctedRead.superseded_by).toBeUndefined();
    expect(correctedRead.supersedes).toBeUndefined();
    expect(correctedRead.interpretations).toEqual([
      { claim_id: P, version: 1, text: text.p, state: conditional, author: OWNER, cited_version: 1 },
      { claim_id: Q, version: 1, text: text.q, state: "Uncertainty", author: OBSERVER, cited_version: 1 },
    ]);
    for (const read of reads) onlyIds(JSON.stringify(read), unique, [P, Q]);

    // The same commit notified the recorder of the client relay, the topic, the agreement and the execution, without any wording or reason.
    const forTopic = async () => (await events(consultant)).filter(entry => entry.notification.topic_id === topic);
    await expect.poll(async () => {
      const seen = new Set((await forTopic()).map(entry => entry.notification.kind));
      return ["client_relay", "topic", "agreement", "execution"].every(kind => seen.has(kind));
    }, live).toBe(true);
    for (const entry of await forTopic()) expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
    for (const page of fixture.pages) {
      const stream = JSON.stringify(await events(page));
      for (const secret of [text.w1, text.w2, text.reason]) expect(stream).not.toContain(secret);
    }

    // S-09: one row for the correction, with the current and earlier wording, the reason, both interpreting claims to review and reconsideration 1.
    const impacts: ImpactReviewRead[] = [];
    for (const page of fixture.pages) {
      impacts.push((await openImpactReview<ImpactReviewRead>(page, topic)).value);
      await impactAt(page, t);
      const row = impactChange(page, t);
      await expect(row).toHaveAttribute("data-change-kinds", "client_statement_recorded");
      await expect(row.locator(`#impact-change-v${t}-causes > li`)).toHaveText([correctionRow(1, 1, 2)]);
      const block = row.locator(`#impact-change-v${t}-client-statement`);
      await expect(block.locator(`blockquote#impact-change-v${t}-client-quote`)).toHaveText(text.w2);
      await expect(block.locator(`#impact-change-v${t}-client-correction`)).toHaveText(new RegExp(`^${escape(`Corrected by ${CONSULTANT} · `)}.+ UTC\\. ${escape(`Reason: ${text.reason}`)}$`));
      await expect(block.getByText("Earlier wording (v1):", { exact: true })).toBeVisible();
      await expect(block.locator(`blockquote#impact-change-v${t}-client-previous-quote`)).toHaveText(text.w1);
      await expect(block.locator(`#impact-change-v${t}-client-previous-source`)).toHaveText(`Said by ${text.speaker} · Email · said on ${date} UTC`);
      const claims = row.locator(`ul#impact-change-v${t}-claims > li`);
      await expect(claims).toHaveCount(2);
      for (const [body, state] of [[text.p, conditional], [text.q, "Uncertainty"]]) {
        const item = claims.filter({ hasText: interpretsRole(body, state) });
        await expect(item).toHaveCount(1);
        await expect(item).toHaveAttribute("data-claim-role", "interprets_client_statement");
      }
      await expect(row.locator(`#impact-change-v${t}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
      // Statement 1 marked nothing, so the row lists no marked records (after the positive block lines above).
      await expect(block.getByRole("heading", { name: "Marked as changed", exact: true })).toHaveCount(0);
    }
    for (const read of impacts) {
      expect(read.changes.map(change => change.topic_version)).toEqual([t]);
      const [change] = read.changes;
      expect(change).toMatchObject({
        topic_version: t, kinds: ["client_statement_recorded"], causes: [correctionRow(1, 1, 2)],
        client_statement: {
          statement: 1, kind: "answer", question: 1, quote: text.w2, targets: [],
          revision: { corrected: { version: 2, reason: text.reason, corrected_by: CONSULTANT, previous: { version: 1, quote: text.w1 } } },
        },
        official: { official_version: 1, reconsideration: { reconsideration: 1, opened_by_this_change: true } },
      });
      expect(change.claims.map(claim => [claim.claim_id, claim.role, claim.review]).sort()).toEqual([
        [P, "interprets_client_statement", "review_needed"], [Q, "interprets_client_statement", "review_needed"],
      ].sort());
      onlyIds(JSON.stringify(read), unique, [P, Q]);
    }

    // The impact area: the irreversible execution is halted; attention asks only the authors of P and Q to review their claims.
    const lists: AttentionList[] = [];
    for (const page of fixture.pages) {
      lists.push(await openTopicAttention<AttentionList>(page, topic));
      await noSurfaceCodes(page);
      await expect(topicLine(page)).toHaveText(new RegExp(`Topic v${t}$`));
      // The executions read starts on the impact area's first visit of this frame.
      const halted = executionsRead<ExecutionsRead>(page, topic, value => value.executions.find(execution => execution.number === 1)?.state === "halted");
      await goToArea(page, "impact");
      await halted;
      await expect(executionItem(page, 1)).toHaveAttribute("data-execution-state", "halted");
    }
    const cause = correctionCause(1, CONSULTANT, 2, t);
    await goToArea(owner, "understanding");
    await expect(understandingSummary(owner).getByText(`Recorded for Topic v${a}; the topic is now at v${t}.`, { exact: true })).toBeVisible();
    await expect(understanding(owner).getByText(cause, { exact: true })).toHaveCount(1);
    await goToArea(owner, "decision");
    await expect(decisionPanel(owner).getByText(cause, { exact: true })).toHaveCount(1);
    await expect(reconsiderationPanel(owner).locator("#decision-reconsideration-causes > li")).toHaveText([opened(t, cause)]);
    await goToArea(owner, "evidence");
    const pArticle = owner.locator(`#${recordAnchor("claim", P)}`);
    await expect(pArticle.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveText(statementChanged);
    const pChanges = pArticle.locator(`ul#${recordAnchor("claim", P)}-client-statement-changes > li > a`);
    await expect(pChanges).toHaveText(["Client statement 1 (now wording v2; cited v1)"]);
    await expect(pChanges).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
    await goToArea(observer, "evidence");
    await expect(observer.locator(`p#${recordAnchor("claim", Q)}-client-statement-changed`)).toHaveText(statementChanged);
    const [ownerList, observerList, consultantList] = lists;
    const impactLink = { label: "Review the impact", anchor: `impact-change-v${t}`, screen: "impact" };
    for (const [list, own, other] of [[ownerList, P, Q], [observerList, Q, P]] as const) {
      const item = changedItem(list, own);
      expect(item, JSON.stringify(list)).toMatchObject({ reason: statementChangedReason, impact: "Your claim may no longer be current.", action: "Review your claim." });
      expect(item!.links).toEqual([{ label: "Open your claim", anchor: `claim-${own}` }, impactLink]);
      expect(changedItem(list, other)).toBeUndefined();
    }
    expect(consultantList.items.filter(item => item.reason === statementChangedReason)).toEqual([]);

    // The owner reviews P, citing statement 1 again at its current wording; the response is lost. The draft keeps its citation
    // baseline: after the review arrives live and after Reload, submitting again sends the identical request and gets the same receipt.
    const review = await form(pArticle, "Review claim");
    const currentChoice = statementCitations(review).getByRole("checkbox", { name: `${choice} · wording v2`, exact: true });
    await expect(currentChoice).toBeChecked();
    await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await review.getByLabel("Review result", { exact: true }).fill(text.review);
    const lostReview = await loseNext(owner, "submit_workbench");
    const reviewArrives = workbenchRead<WorkbenchView>(owner, value => value.claims.find(claim => claim.claim_id === P)?.version === 2);
    await review.getByRole("button", { name: "Review claim", exact: true }).click();
    await expect(review.getByRole("alert")).toHaveText(formUnknown);
    const lost = lostReview();
    const lostBody = JSON.parse(lost.body) as { request: { action: ReviewClaimAction } };
    expect(lostBody.request.action.ReviewClaim.version).toBe(1);
    expect(lostBody.request.action.ReviewClaim.interprets).toEqual([{ statement: 1, version: 2 }]);
    const receipt = JSON.parse(lost.text);
    const arrived = await reviewArrives;
    expect(arrived.value.claims.find(claim => claim.claim_id === P)?.interprets).toEqual([{ statement: 1, version: 2 }]);
    expect(arrived.value.client_statements).toEqual([
      { statement: 1, version: 2, kind: "answer", question: 1, recorder: CONSULTANT, source_time_micros: utcMidnight(date) },
    ]);
    await expect(review.getByRole("alert")).toHaveText(formUnknown);
    const reloaded = workbenchRead<WorkbenchView>(owner, value => value.claims.find(claim => claim.claim_id === P)?.version === 2);
    await reloadWorkbench(owner);
    await reloaded;
    const kept = await form(owner.locator(`#${recordAnchor("claim", P)}`), "Review claim");
    await expect(kept.getByLabel("Review result", { exact: true })).toHaveValue(text.review);
    await expect(kept.getByRole("alert")).toHaveText(formUnknown);
    await expect(statementCitations(kept).getByRole("checkbox", { name: `${choice} · wording v2`, exact: true })).toBeChecked();
    const confirmed = await commitWorkbench<ReviewClaimAction>(owner, kept, "Review claim");
    expect(confirmed.request.postData()).toBe(lost.body);
    expect(confirmed.result).toEqual(receipt);

    // Only P's review line goes: Q still needs review on the observer's S-02, and P's attention item and S-11 stale line are gone.
    await expect(owner.locator(`#${recordAnchor("claim", P)}`).getByText(`Uncertainty · Claim · Contributor: ${OWNER}`, { exact: true })).toBeVisible();
    await expect(owner.locator(`p#${recordAnchor("claim", P)}-client-statement-changed`)).toHaveCount(0);
    await expect(observer.locator(`p#${recordAnchor("claim", Q)}-client-statement-changed`)).toHaveText(statementChanged);
    const after = await openTopicAttention<AttentionList>(owner, topic);
    await noSurfaceCodes(owner);
    expect(after.items.some(item => item.reason.startsWith(`The topic changed after your understanding check at Topic v${a} (`)), JSON.stringify(after)).toBe(true);
    expect(changedItem(after, P)).toBeUndefined();
    const relay = await openClientRelay<ClientRelayView>(owner, topic);
    await expect(clientRelay(owner).locator("#client-statement-1-interpretation-2-stale")).toHaveText(staleLine(1, 2));
    await expect(clientRelay(owner).locator("#client-statement-1-interpretation-1-stale")).toHaveCount(0);
    expect(statementOf(relay.value, 1)?.interpretations).toEqual([
      { claim_id: P, version: 2, text: text.p, state: "Uncertainty", author: OWNER },
      { claim_id: Q, version: 1, text: text.q, state: "Uncertainty", author: OBSERVER, cited_version: 1 },
    ]);
  } finally { await fixture.close(); }
});

test("any member records what the client said later against a marked answer and the context advances once, an unrelated correction changes nothing else, refused corrections and later statements write nothing, and a removed recorder's retry is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const ids = { a: "" };
  const text = { a: "" };
  const outside = { x: "", y: "", yTitle: "", ownerId: "" };
  const fixture = await setupDecisionTopic(browser, "client-correction-later", (directory, topic, unique) => {
    text.a = `Only the finance team uses the pilot ${unique}`;
    ids.a = workbench(directory, topic, OWNER, {
      RecordClaim: { body: text.a, form: "Claim", state: conditional, evidence: [], condition: `Confirm with the client PM ${unique}`, scope: null, review_result: null },
    }).target_id;
    // Topic X has the consultant as a member and four opinions of its own; topic Y is the owner's alone.
    const x = seedTopicAccounts(directory, `client-correction-x-${unique}`, {
      owner: OWNER, title: `Client correction X ${unique}`, purpose: "Keep another topic of the consultant", members: [CONSULTANT],
      related: [{ handle: OWNER, reason: `Owns topic X ${unique}` }],
    });
    outside.x = x.topic;
    outside.ownerId = x.accountId(OWNER);
    outside.yTitle = `Client correction Y ${unique}`;
    outside.y = seedTopicAccounts(directory, `client-correction-y-${unique}`, {
      owner: OWNER, title: outside.yTitle, purpose: "Keep a topic without the consultant", members: [], related: [{ handle: OWNER, reason: `Owns topic Y ${unique}` }],
    }).topic;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const speaker = `Mr. Park, client lead ${unique}`;
    const said = {
      w1: `Only finance uses it at first ${unique}.`,
      w2: `Reports go out every Monday ${unique}.`,
      w2Corrected: `Reports go out every Tuesday ${unique}.`,
      w3: `Finance and audit both use it at first ${unique}.`,
      reason: `The day was misheard on the call ${unique}`,
    };

    // The owner checks their understanding, so S-07 can name what later made it not current.
    await goToArea(owner, "understanding");
    const question = `What does the client pilot include ${unique}?`;
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(question);
    await submitTo(owner, add, "Add key question", "understanding");
    await checkUnderstanding(owner, question, `Owner understands the client pilot ${unique}`, `Owner checked the client pilot ${unique}`);
    const a = await topicVersion(owner);
    const t1 = a + 1;

    // Topic X gets statements 1 to 4; topic T gets questions 1 and 2.
    await openClientRelay<ClientRelayView>(consultant, outside.x);
    for (let index = 1; index <= 4; index += 1) {
      const recorded = await recordClientOpinion(consultant, { quote: `X opinion ${index} ${unique}.`, speaker, channel: "call", date });
      expect(recorded.result).toMatchObject({ statement: index });
    }
    await openClientRelay<ClientRelayView>(consultant, topic);
    for (const [index, asked] of [`Which teams use the pilot first ${unique}?`, `When do reports go out ${unique}?`].entries()) {
      expect((await poseClientQuestion<PoseRequest>(consultant, asked)).result).toMatchObject({ question: index + 1 });
    }
    // Statement 1 answers question 1 and marks claim A (Topic v{t1}); statement 2 answers question 2 and marks nothing.
    const first = await recordClientAnswer<AnswerRequest>(consultant, 1, { quote: said.w1, speaker, channel: "meeting", date, marks: [claimBox(text.a, conditional)] });
    expect(first.result).toMatchObject({ question: 1, statement: 1, context_topic_version: t1 });
    const second = await recordClientAnswer<AnswerRequest>(consultant, 2, { quote: said.w2, speaker, channel: "call", date });
    expect(second.result).toMatchObject({ question: 2, statement: 2 });
    await expect(topicLine(owner)).toHaveText(new RegExp(`Topic v${t1}$`), live);

    // The recorder corrects the unrelated statement 2: a receipt without a context version, the topic stays at v{t1}, and the
    // owner gets client relay notifications only.
    await probe(owner);
    const ownerSeesCorrection = workbenchRead<WorkbenchView>(owner, value => value.client_statements?.find(item => item.statement === 2)?.version === 2);
    const R = await correctClientStatement<CorrectRequest>(consultant, 2, { quote: said.w2Corrected, speaker, channel: "call", date, reason: said.reason });
    expect(Object.keys(R.payload.request).sort()).toEqual(correctKeys);
    expect(R.payload.request).toMatchObject({ statement: 2, version: 1, quote: said.w2Corrected, reason: said.reason });
    expect(Object.keys(R.result).sort()).toEqual(correctionResultKeys);
    expect(R.result).toMatchObject({ statement: 2, version: 2 });
    await ownerSeesCorrection;
    await expect(topicLine(owner)).toHaveText(new RegExp(`Topic v${t1}$`));
    const forTopic = async () => (await events(owner)).filter(entry => entry.notification.topic_id === topic);
    await expect.poll(async () => (await forTopic()).filter(entry => entry.notification.kind === "client_relay").length, live).toBeGreaterThanOrEqual(1);
    expect([...new Set((await forTopic()).map(entry => entry.notification.kind))]).toEqual(["client_relay"]);
    const quiet = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(quiet.value.changes.map(change => change.topic_version)).toEqual([t1]);
    await expect(impactReview(owner).locator("ol#impact-changes > li")).toHaveCount(1);
    await expect(clientStatement(consultant, 2)).toHaveAttribute("data-statement-version", "2");
    await expect(clientStatement(consultant, 2).locator("#client-statement-2-correction-2-context")).toHaveCount(0);

    // The observer, who recorded nothing, records what the client said later than statement 1, marking nothing.
    await openClientRelay<ClientRelayView>(owner, topic);
    await openClientRelay<ClientRelayView>(observer, topic);
    const othersSee = [owner, consultant].map(page => clientRelayRead<ClientRelayView>(page, value => statementOf(value, 1)?.superseded_by === 3));
    await form(clientStatement(observer, 1), laterForm);
    await expect(formRegion(observer, "client-statement-1-later").locator("#client-statement-1-later-note")).toHaveText(laterHelp(1));
    const S = await recordLaterStatement<SupersedeRequest>(observer, 1, { quote: said.w3, speaker, channel: "meeting", date });
    expect(Object.keys(S.payload.request).sort()).toEqual(supersedeKeys);
    expect(S.payload.request).toEqual({
      command_id: commandId, topic_id: topic, supersedes: 1, quote: said.w3, speaker, channel: "meeting", source_time_micros: utcMidnight(date),
    });
    expect(Object.keys(S.result).sort()).toEqual(advancedSupersessionResultKeys);
    expect(S.result).toMatchObject({ statement: 3, supersedes: 1, context_topic_version: t1 + 1 });
    await Promise.all(othersSee);

    // Every S-11 keeps statement 1 as what the client said earlier, links both ways, and lists statement 3 under the same question.
    for (const page of fixture.pages) {
      const old = clientStatement(page, 1);
      await expect(old).toHaveAttribute("data-statement-state", "superseded", live);
      await expect(old).toHaveAttribute("data-statement-version", "1");
      await expect(old.locator("blockquote#client-statement-1-quote")).toHaveText(said.w1);
      const marker = old.locator("#client-statement-1-superseded");
      await expect(marker).toHaveText(supersededLine(3));
      await expect(marker).toHaveAttribute("data-record-kind", "superseded_client_statement");
      await expect(old.locator("a#client-statement-1-superseded-link")).toHaveText("Go to statement 3");
      await expect(old.locator("a#client-statement-1-superseded-link")).toHaveAttribute("href", "#client-statement-3");
      expect(await clientQuestion(page, 1).locator("ul#client-question-1-answers > li").evaluateAll(items => items.map(item => item.id)))
        .toEqual(["client-statement-1", "client-statement-3"]);
      const latest = clientStatement(page, 3);
      await expect(latest).toHaveAttribute("data-statement-state", "current");
      await expect(latest.locator("blockquote#client-statement-3-quote")).toHaveText(said.w3);
      await expect(latest.locator("#client-statement-3-supersedes")).toHaveText(supersedesLine(1));
      await expect(latest.locator("a#client-statement-3-supersedes-link")).toHaveText("Go to statement 1");
      await expect(latest.locator("a#client-statement-3-supersedes-link")).toHaveAttribute("href", "#client-statement-1");
      await expect(latest.locator("#client-statement-3-supersedes-context")).toHaveText(`Recording it advanced the existing context at Topic v${t1 + 1}.`);
      await expect(latest.locator("a#client-statement-3-supersedes-impact")).toHaveText("Review the impact");
      await expect(latest.locator("a#client-statement-3-supersedes-impact")).toHaveAttribute("href", `/topics/${topic}/impact#impact-change-v${t1 + 1}`);
      // Only the latest statement offers a later statement (positive first); both keep the correction's opener.
      await expect(formOpener(latest, laterForm)).toHaveCount(1);
      await expect(formOpener(old, laterForm)).toHaveCount(0);
      await expect(formOpener(old, correctForm)).toHaveCount(1);
      await clientRelayAt(page, t1 + 1, live);
    }
    const relayReads = [await reloadClientRelay<ClientRelayView>(owner), await reloadClientRelay<ClientRelayView>(observer)];
    expect({ ...relayReads[0], read_at_micros: 0 }).toEqual({ ...relayReads[1], read_at_micros: 0 });
    expect(statementOf(relayReads[0], 1)).toMatchObject({ statement: 1, quote: said.w1, superseded_by: 3 });
    expect(statementOf(relayReads[0], 3)).toMatchObject({ statement: 3, quote: said.w3, recorder: OBSERVER, supersedes: { statement: 1, context_topic_version: t1 + 1 } });
    expect(statementOf(relayReads[0], 3)?.superseded_by).toBeUndefined();
    expect(statementOf(relayReads[0], 1)?.supersedes).toBeUndefined();

    // S-09 lists the later statement with what the client said earlier.
    const impact = await openImpactReview<ImpactReviewRead>(observer, topic);
    const row = impactChange(observer, t1 + 1);
    await expect(row.locator(`#impact-change-v${t1 + 1}-causes > li`)).toHaveText([supersedeRow(3, 1, 1)]);
    const block = row.locator(`#impact-change-v${t1 + 1}-client-statement`);
    await expect(block.locator(`blockquote#impact-change-v${t1 + 1}-client-quote`)).toHaveText(said.w3);
    await expect(block.locator(`#impact-change-v${t1 + 1}-client-supersedes`)).toHaveText("Supersedes client statement 1. What the client said earlier:");
    await expect(block.locator(`blockquote#impact-change-v${t1 + 1}-client-previous-quote`)).toHaveText(said.w1);
    await expect(block.getByRole("link", { name: "Open statement 1", exact: true })).toHaveAttribute("href", `/topics/${topic}/client-relay#client-statement-1`);
    await expect(block.getByRole("heading", { name: "Marked as changed", exact: true })).toHaveCount(0);
    const superseding = impact.value.changes.find(change => change.topic_version === t1 + 1);
    expect(superseding, JSON.stringify(impact.value)).toMatchObject({
      kinds: ["client_statement_recorded"], causes: [supersedeRow(3, 1, 1)],
      client_statement: { statement: 3, kind: "answer", question: 1, quote: said.w3, targets: [], revision: { supersedes: { statement: 1, previous: { version: 1, quote: said.w1 } } } },
    });
    expect(impact.value.changes.map(change => change.topic_version)).toEqual([t1 + 1, t1]);

    // S-02 offers statement 3 as current and statement 1 as superseded; the owner's S-07 names the later statement as the cause.
    const candidates = workbenchRead<WorkbenchView>(owner, value => value.client_statements?.length === 3);
    await openUnderstanding(owner, topic, null);
    const offered = (await candidates).value.client_statements!;
    expect(offered.find(item => item.statement === 1)).toMatchObject({ version: 1, superseded_by: 3 });
    expect(offered.find(item => item.statement === 2)).toMatchObject({ version: 2 });
    expect(Object.keys(offered.find(item => item.statement === 3)!)).not.toContain("superseded_by");
    await readyUnderstanding(owner);
    await expect(understandingSummary(owner).getByText(`Recorded for Topic v${a}; the topic is now at v${t1 + 1}.`, { exact: true })).toBeVisible();
    await expect(understanding(owner).getByText(supersedeCause(3, OBSERVER, 1, t1 + 1), { exact: true })).toHaveCount(1);

    // Refused requests write nothing.
    const again = await replay(observer, S.request, freshCommand(S.payload));
    expect(again.ok).toBe(false);
    expect(refusalCode(again.text)).toEqual("StatementSuperseded");
    const stale = await replay(consultant, R.request, freshCommand(R.payload, { version: 1 }));
    expect(stale.ok).toBe(false);
    expect(refusalCode(stale.text)).toEqual("ContextChanged");
    const unknown = await replay(consultant, R.request, freshCommand(R.payload, { statement: 999 }));
    const zero = await replay(consultant, R.request, freshCommand(R.payload, { statement: 0 }));
    const foreign = await replay(consultant, R.request, freshCommand(R.payload, { statement: 4 }));
    expect(unknown.ok).toBe(false);
    expect(refusalCode(unknown.text)).toEqual("NoSuchClientStatement");
    expect(unknown.text).not.toMatch(uuid);
    expect(zero).toEqual(unknown);
    expect(foreign).toEqual(unknown);
    const reasonRefused = await replay(consultant, R.request, freshCommand(R.payload, { version: 2, reason: "Typo\u0085" }));
    expect(reasonRefused.ok).toBe(false);
    expect(refusalCode(reasonRefused.text)).toEqual({ ControlCharacters: {"field": "ClientCorrectionReason"} });
    const quoteRefused = await replay(consultant, R.request, freshCommand(R.payload, { version: 2, quote: `\u0085${said.w2Corrected}` }));
    expect(quoteRefused.ok).toBe(false);
    expect(refusalCode(quoteRefused.text)).toEqual({ ControlCharacters: {"field": "ClientQuote"} });
    const byOwner = await replay(owner, R.request, freshCommand(R.payload, { version: 2 }));
    expect(byOwner.ok).toBe(false);
    expect(refusalCode(byOwner.text)).toEqual("NotStatementRecorder");
    expect(byOwner.text).not.toMatch(uuid);
    const nonmember = await replay(consultant, R.request, freshCommand(R.payload, { topic_id: outside.y }));
    const missingTopic = await replay(consultant, R.request, freshCommand(R.payload, { topic_id: randomUUID() }));
    expect(nonmember.ok).toBe(false);
    expectUnknownTarget(nonmember.text);
    expect(nonmember).toEqual(missingTopic);
    await noLeaks(consultant, [outside.yTitle]);
    const settled = await reloadClientRelay<ClientRelayView>(consultant);
    expect(numbersOf(settled)).toEqual([1, 2, 3]);
    expect(settled.topic_version).toBe(t1 + 1);
    expect(statementOf(settled, 2)?.corrections?.map(item => item.version)).toEqual([2]);
    expect(statementOf(settled, 2)?.quote).toBe(said.w2Corrected);
    await expect(clientStatement(consultant, 2)).toHaveAttribute("data-statement-version", "2");

    // Replay is authorized first: once the recorder is removed, R itself is `not found`, not its receipt, and the correction stays.
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.ownerId, "--member-handle", CONSULTANT]);
    await expect(topicRevoked(consultant)).toBeVisible(cliLive);
    const revoked = await replay(consultant, R.request, R.payload);
    expect(revoked.ok).toBe(false);
    expectUnknownTarget(revoked.text);
    expect(revoked).toEqual(missingTopic);
    await openClientRelay<ClientRelayView>(owner, topic);
    await expect(clientStatement(owner, 2)).toHaveAttribute("data-statement-version", "2");
    await expect(corrections(owner, 2)).toHaveCount(1);
  } finally { await fixture.close(); }
});

test("a correction and a later statement whose responses are lost are confirmed by resending their exact requests after a live update and Read again, recording each once, while the topic stays as it was", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "client-correction-lost", () => {});
  try {
    const [owner, , consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const date = utcDay(-1);
    const said = { quote: `Only finance uses it at first ${unique}.`, speaker: `Ms. Han, client PM ${unique}`, channel: "meeting" as const, date };
    const text = {
      w2: `Only finance and audit use it at first ${unique}.`,
      w3: `Audit joins from the second month ${unique}.`,
      reason: `The meeting notes left out the audit team ${unique}`,
    };

    // The owner's freshly loaded decision area is the topic version baseline.
    await readyDecision(owner);
    const versionLine = await topicLine(owner).innerText();
    const a = Number(versionLine.match(/Topic v(\d+)$/)![1]);
    await openClientRelay<ClientRelayView>(consultant, topic);
    expect((await poseClientQuestion<PoseRequest>(consultant, `Which teams use the pilot first ${unique}?`)).result).toMatchObject({ question: 1 });
    expect((await recordClientAnswer<AnswerRequest>(consultant, 1, said)).result).toMatchObject({ question: 1, statement: 1 });
    await openClientRelay<ClientRelayView>(owner, topic);
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-statement-version", "1");

    // The correction form starts with the current wording; submitting it unchanged reports it on the quote at once, focuses it and sends nothing.
    const correct = await form(clientStatement(consultant, 1), correctForm);
    const quote = correct.getByRole("textbox", { name: quoteBox, exact: true });
    await expect(quote).toHaveValue(said.quote);
    await expect(correct.getByRole("textbox", { name: speakerBox, exact: true })).toHaveValue(said.speaker);
    await expect(correct.getByRole("textbox", { name: dateBox, exact: true })).toHaveValue(date);
    await correct.getByRole("textbox", { name: reasonBox, exact: true }).fill(text.reason);
    const sent: string[] = [];
    const count = (request: Request) => { if (request.url().includes("correct_client_statement")) sent.push(request.url()); };
    consultant.on("request", count);
    await correct.getByRole("button", { name: "Correct record", exact: true }).click();
    const status = await expectFormStatus(consultant, "client-statement-1-correct", notSubmitted(1));
    await expectFieldProblems([[quote, nothingToCorrect]]);
    await expect(quote).toBeFocused();
    consultant.off("request", count);
    expect(sent).toEqual([]);

    // The correction commits but its response is lost.
    const lostCorrection = await loseNext(consultant, "correct_client_statement");
    const filled = await fillClientCorrection(consultant, 1, { ...said, quote: text.w2, reason: text.reason });
    await filled.getByRole("button", { name: "Correct record", exact: true }).click();
    await expectFormStatus(consultant, "client-statement-1-correct", formUnknown);
    const lost = lostCorrection();
    const lostBody = JSON.parse(lost.body) as { request: CorrectRequest };
    expect(lostBody.request).toEqual({
      command_id: commandId, topic_id: topic, statement: 1, version: 1, quote: text.w2, speaker: said.speaker, channel: "meeting", source_time_micros: utcMidnight(date),
      reason: text.reason,
    });
    const lostResult = JSON.parse(lost.text) as ClientCorrectionResult;
    expect(Object.keys(lostResult).sort()).toEqual(correctionResultKeys);
    expect(lostResult).toMatchObject({ statement: 1, version: 2 });

    // The owner's S-11 shows it live; through Read again the form stays open with the corrected wording and the unknown outcome, and the same
    // submission resends the exact retained request (the form's baseline stays wording v1 though the read moved to v2).
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-statement-version", "2", live);
    const correctionKept = async () => {
      await expect(formOpener(clientStatement(consultant, 1), correctForm)).toHaveAttribute("aria-expanded", "true");
      await expect(formRegion(consultant, "client-statement-1-correct")).toBeVisible();
      await expectFormStatus(consultant, "client-statement-1-correct", formUnknown);
      await expect(filled.getByRole("textbox", { name: quoteBox, exact: true })).toHaveValue(text.w2);
      await expect(filled.getByRole("textbox", { name: reasonBox, exact: true })).toHaveValue(text.reason);
    };
    await correctionKept();
    const reloaded = await reloadClientRelay<ClientRelayView>(consultant);
    expect(statementOf(reloaded, 1)?.corrections?.map(item => item.version)).toEqual([2]);
    await expect(clientStatement(consultant, 1)).toHaveAttribute("data-statement-version", "2");
    await correctionKept();
    const posted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("correct_client_statement"));
    const confirmed = (await relaySubmit<CorrectRequest, ClientCorrectionResult>(consultant, filled, correctForm, "correct_client_statement")).result;
    expect((await posted).request().postData()).toBe(lost.body);
    expect(confirmed).toMatchObject({ statement: lostResult.statement, version: lostResult.version });
    await expectFormOutcome(consultant, "client-statement-1-correct", correctionResult(1, 2));
    await expect(clientStatement(consultant, 1)).toBeFocused();
    await expect(status).toHaveCount(0);
    await expect(corrections(consultant, 1)).toHaveCount(1);
    const repeated = await replay(consultant, lost.request, lostBody);
    expect(repeated.ok, repeated.text).toBe(true);
    expect(JSON.parse(repeated.text)).toMatchObject({ statement: 1, version: 2 });
    expect(statementOf(await reloadClientRelay<ClientRelayView>(consultant), 1)?.corrections?.map(item => item.version)).toEqual([2]);

    // The later statement commits but its response is lost.
    const lostLater = await loseNext(consultant, "supersede_client_statement");
    const laterFilled = await fillLaterStatement(consultant, 1, { quote: text.w3, speaker: said.speaker, channel: "call", date });
    await laterFilled.getByRole("button", { name: "Record later statement", exact: true }).click();
    const laterStatus = await expectFormStatus(consultant, "client-statement-1-later", formUnknown);
    const lostSupersede = lostLater();
    const lostSupersedeBody = JSON.parse(lostSupersede.body) as { request: SupersedeRequest };
    expect(Object.keys(lostSupersedeBody.request).sort()).toEqual(supersedeKeys);
    expect(lostSupersedeBody.request).toEqual({
      command_id: commandId, topic_id: topic, supersedes: 1, quote: text.w3, speaker: said.speaker, channel: "call", source_time_micros: utcMidnight(date),
    });
    const lostSupersession = JSON.parse(lostSupersede.text) as ClientSupersessionResult;
    expect(Object.keys(lostSupersession).sort()).toEqual(supersessionResultKeys);
    expect(lostSupersession).toMatchObject({ statement: 2, supersedes: 1 });

    // The owner sees statement 1 superseded live; after Read again statement 1 is superseded, yet its unconfirmed later statement keeps its
    // opener, form, inputs and unknown outcome, and the same submission confirms it once; only then does the opener go.
    await expect(clientStatement(owner, 1)).toHaveAttribute("data-statement-state", "superseded", live);
    const afterLater = await reloadClientRelay<ClientRelayView>(consultant);
    expect(numbersOf(afterLater)).toEqual([1, 2]);
    await expect(clientStatement(consultant, 1)).toHaveAttribute("data-statement-state", "superseded");
    const laterOpener = formOpener(clientStatement(consultant, 1), laterForm);
    await expect(laterOpener).toHaveAttribute("aria-expanded", "true");
    await expect(formRegion(consultant, "client-statement-1-later")).toBeVisible();
    await expectFormStatus(consultant, "client-statement-1-later", formUnknown);
    await expect(laterFilled.getByRole("textbox", { name: quoteBox, exact: true })).toHaveValue(text.w3);
    await expect(laterFilled.getByRole("button", { name: "Record later statement", exact: true })).toBeEnabled();
    const laterPosted = consultant.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("supersede_client_statement"));
    const laterConfirmed = (await relaySubmit<SupersedeRequest, ClientSupersessionResult>(consultant, laterFilled, laterForm, "supersede_client_statement")).result;
    expect((await laterPosted).request().postData()).toBe(lostSupersede.body);
    expect(laterConfirmed).toMatchObject({ statement: 2, supersedes: 1 });
    await expectFormOutcome(consultant, "client-statement-1-later", laterResult(2, 1));
    await expect(clientStatement(consultant, 2)).toBeFocused();
    await expect(laterOpener).toHaveCount(0);
    await expect(laterStatus).toHaveCount(0);
    expect(await clientQuestion(consultant, 1).locator("ul#client-question-1-answers > li").evaluateAll(items => items.map(item => item.id)))
      .toEqual(["client-statement-1", "client-statement-2"]);
    const repeatedLater = await replay(consultant, lostSupersede.request, lostSupersedeBody);
    expect(repeatedLater.ok, repeatedLater.text).toBe(true);
    expect(JSON.parse(repeatedLater.text)).toMatchObject({ statement: 2, supersedes: 1 });
    expect(numbersOf(await reloadClientRelay<ClientRelayView>(consultant))).toEqual([1, 2]);

    // Statement 1 marked nothing and no claim cites it: the topic, S-09 and S-02 stay at Topic v{a}.
    await clientRelayAt(owner, a);
    const impact = await openImpactReview<ImpactReviewRead>(owner, topic);
    expect(impact.value.changes).toEqual([]);
    await openTopic(owner, topic);
    await expect(topicLine(owner)).toHaveText(versionLine);
  } finally { await fixture.close(); }
});
