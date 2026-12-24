import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser } from "@playwright/test";
import {
  adoptKeyQuestions, aiGeneratedNotice, answerExpertRequest, answerMarker, ask as askPrivately, askButton, attentionItems, attentionReasons, attentionRead, attentionText, checkForm, checkOpener,
  chooseFacilitationMode, commandId, composeExpertRequest, composer, decisionPanel, disagree, earlierAnswer, events, expectNextStep, expectTopicVersion, expertOpener, expertReuse, findExpertAnswers,
  findReuseCandidates, form, openCheckForm, openFacilitationMode, answerQuestion, fillCheckReason, markPoint, toStepShowing,
  formOpener, goToArea, incoming, incomingRead, itemLines,
  kinds, latestCheck, lookupExpertAnswers, nextStep, noLeaks, noUnderstanding, notShared, openReview, openSession, openTopic, perspectiveReason, privateBlock, privatePanel, privatePanelToggle, probe, proposalsOf,
  qaArticle, questionInput, remaining, requestPreview, reusedExpert, reuseCandidates, run, runBreadthDepthCheck, sendExpertRequest, sentAnswerLabel, sentItem, sentList, sessionStatus, shareQaWith,
  recordAnchor, signIn, submitUnderstanding, topicVersion, understand, understanding, workbench, register,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 4) throw new Error("Epic integration scenarios require IDEAPOT_QUESTION_LIMIT >= 4");

type Answer = { evidence: string[]; follow_up: { question: string; reason: string } | null };
type Proposal = { proposal: number; question: string; misunderstandings: string[] };
type Proposals = { status: "current" | "stale" | "revoked"; questions: Proposal[]; adopted_for_topic_version?: number; replaces_current: boolean };
type Session = {
  session_id: string; remaining: number;
  turns: { turn_id: string; question: string; facilitation_mode?: string; answer: Answer }[];
  breadth_depth_checks?: { check_id: string; proposals?: Proposals }[];
};
type Candidate = { session_id: string; turn_id: string; source: "own" | "shared"; author: string; question: string; facilitation_mode?: string; changed_context: ("claim" | "invariant" | "material")[] };
type ExpertCandidate = { member_id: string; handle: string; reason: string };
type CreateRequest = { session_id: string; command_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string };
type ExpertRequest = {
  request_id: string; session_id: string; topic_id: string; recipient_id: string; source_turn_id: string; question: string; reason: string; context_topic_version: number;
  status: "pending" | "unresolved"; blocked_by?: string; remaining: number; recipient_handle?: string; recipient_can_see: boolean; sent_at_micros?: number;
};
type Incoming = { request_id: string; requester: string; question: string; reason: string; context_topic_version: number; sent_at_micros: number };
type AnswerCandidate = { request_id: string; source: "answer_to_you" | "your_answer"; author: string; requester: string; question: string; answer: string; context_topic_version: number; changed_context: ("claim" | "invariant" | "material")[] };
type Item = {
  item_key: string; category: string; importance: string; topic_id: string; topic_title: string; reason: string; impact: string; action: string;
  links: { label: string; anchor: string }[]; since_micros: number; read: boolean; announce: boolean;
};
type AttentionList = { schema_version: number; scope_topic_id: string | null; read_at_micros: number; items: Item[] };
type CheckPayload = { request: { session_id: string; command_id: string; areas: { label: string; importance: string }[] } };
type AdoptPayload = { request: { session_id: string; command_id: string; check_id: string; questions: { proposal: number; question: string }[] } };
type Mark = "unmarked" | "understood" | "disagree";
type AlignmentAction = {
  topic_version: number;
  answers: { question_id: string; answer: string; meaning_unclear: boolean }[];
  reason: string;
  personal?: { set_id: string; answers: { question_id: string; answer: string; marks: Mark[] }[] };
};

// The fake model's designated proposals (crates/server/src/test_model.rs).
const areaQuestion = "How would you explain requested area 1 in your own words?";
const costQuestion = "How would you explain operating cost in your own words?";
const recordQuestion = "Which record would most change your understanding of this topic?";
const costPoint = "The records you can access do not show operating cost as settled.";
const recordPoints = ["The records you can access describe the pilot as limited to two teams.", "No record you can access gives a final rollout date."];
const ownerProposals: Proposal[] = [
  { proposal: 1, question: areaQuestion, misunderstandings: [costPoint] },
  { proposal: 2, question: recordQuestion, misunderstandings: recordPoints },
];
const generated = "Generated content (not verified)";
const privateLegend = "Your private key questions (only you can see these)";
const staleProposals = "These proposals are out of date because evidence they used changed. Run a new check to get current questions.";
const revokedProposals = "These proposals are no longer available because access to a source they used changed.";
const staleSet = "Your private key questions are out of date because evidence they used changed. They are not required now. Run a new breadth and depth check for current questions.";
const revokedSet = "Your private key questions are no longer available because access to a source they used changed. They are not required now.";
const staleAnswer = "Evidence changed — regenerate before use";
const dissent = `An objection by ${handles[2]} remains unresolved.`;
const reasons = {
  incoming: `${handles[0]} asked you a clarification question.`,
  answered: `${handles[1]} answered your request.`,
  unsent: `Your request to ${handles[1]} was saved but not sent.`,
  claimChanged: "Evidence you cited changed after you recorded this claim.",
};
const incomingKeys = ["context_topic_version", "question", "reason", "request_id", "requester", "sent_at_micros"];
const dissentHeading = "Important · Dissent and conditional premises";
const pendingVisible = `Pending — ${handles[1]} can see this request. No response yet.`;
const pendingHidden = "Pending — the recipient can no longer see this request. The question it used is not returned.";
const noDecision = "No decision wording yet";

test("a chosen facilitation mode, existing answers, an expert exchange and each member's attention list stay scoped and presume no agreement", async ({ browser }) => {
  const fixture = await setup(browser);
  try {
    const [owner, expert, bystander] = fixture.pages;
    const { unique, topic } = fixture;
    await probe(bystander);
    await expect.poll(async () => (await events(bystander)).length).toBe(1);
    expect((await events(bystander))[0].notification).toMatchObject({ kind: "resync", topic_id: null });

    // An explicit clarification question: the mode is recorded, shown and reset.
    await openSession(owner);
    await chooseFacilitationMode(owner, "clarification");
    const question = `Which pilot evidence should we trust ${unique}`;
    const { session } = await askPrivately<Session>(owner, question);
    expect(session.turns[0].facilitation_mode).toBe("clarification");
    const marker = answerMarker(session);
    await expect(qaArticle(owner, question).getByText("Facilitation mode: Clarification", { exact: true })).toBeVisible();
    await expect(aiGeneratedNotice(qaArticle(owner, question))).toHaveText(generated);
    await expect(await openFacilitationMode(owner)).toHaveValue("");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await shareQaWith(owner, [handles[1], handles[2]], handles[1]);

    // The owner's own earlier answer is optional; only an actual re-ask debits.
    const variant = `${question.toUpperCase()}?`;
    await chooseFacilitationMode(owner, "clarification");
    const own = await findReuseCandidates<Candidate>(owner, variant);
    expect(own).toHaveLength(1);
    expect(own[0]).toMatchObject({ source: "own", author: "You", facilitation_mode: "clarification", session_id: session.session_id, turn_id: session.turns[0].turn_id });
    await reuseCandidates(owner).getByRole("button", { name: "Ask again", exact: true }).click();
    await expect(reuseCandidates(owner)).toHaveCount(0);
    await expect(questionInput(owner)).toHaveValue(variant);
    await expect(await openFacilitationMode(owner)).toHaveValue("clarification");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    const second = await askPrivately<Session>(owner, variant);
    expect(second.session.turns[1].facilitation_mode).toBe("clarification");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);

    // The related expert who was shared Q&A 1 is offered it for the same question; using it only reads.
    await openSession(expert);
    await chooseFacilitationMode(expert, "clarification");
    const shared = await findReuseCandidates<Candidate>(expert, question);
    expect(shared).toHaveLength(1);
    expect(shared[0]).toMatchObject({ source: "shared", author: handles[0], session_id: session.session_id, turn_id: session.turns[0].turn_id, changed_context: [], facilitation_mode: "clarification" });
    const offer = reuseCandidates(expert).getByRole("listitem");
    await expect(offer.getByText(perspectiveReason, { exact: true })).toBeVisible();
    const used = expert.waitForResponse(response => response.request().method() === "POST" && response.url().includes("read_reuse_candidate"));
    await offer.getByRole("button", { name: "Use this answer", exact: true }).click();
    expect((await used).ok()).toBe(true);
    await expect(earlierAnswer(expert, handles[0]).getByText(marker, { exact: true })).toBeVisible();
    await expect(remaining(expert)).toHaveText(`Remaining questions: ${questionLimit}`);
    await noUnderstanding(expert);

    // The composer offers both related members and chooses nobody for the owner.
    const listed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await expertOpener(owner, 1).click();
    const offered = await (await listed).json() as ExpertCandidate[];
    expect([...offered].sort((a, b) => a.handle.localeCompare(b.handle))).toEqual([
      { member_id: fixture.consultantId, handle: handles[2], reason: `Reviews pilot costs ${unique}` },
      { member_id: fixture.expertId, handle: handles[1], reason: `Reviews pilot evidence ${unique}` },
    ]);
    const choice = composer(owner).getByRole("form", { name: "Expert request", exact: true });
    await expect(choice.getByRole("radio")).toHaveCount(2);
    for (const handle of [handles[1], handles[2]]) await expect(choice.getByRole("radio", { name: handle, exact: true })).not.toBeChecked();
    await composer(owner).getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(composer(owner)).toHaveCount(0);

    const expertQuestion = `Which pilot evidence needs an expert ${unique}?`;
    const expertReason = `The rollout depends on that evidence ${unique}`;
    await composeExpertRequest(owner, 1, handles[1], expertQuestion, expertReason);
    await expect(requestPreview(owner).locator("p")).toHaveText([
      `Topic: ${fixture.title}`,
      `To: ${handles[1]}`,
      `Related because: Reviews pilot evidence ${unique}`,
      `Question: ${expertQuestion}`,
      `Reason: ${expertReason}`,
      `Visible to: you and ${handles[1]} only`,
      notShared,
      `Sending uses 1 of the ${questionLimit - 2} questions left in this private session.`,
    ]);
    const delivered = incomingRead<Incoming>(expert, topic, items => items.length === 1);
    const requested = attentionRead<AttentionList>(expert, topic, list => list.items.some(item => item.reason === reasons.incoming));
    const { sent } = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);
    expect(sent).toMatchObject({ status: "pending", recipient_can_see: true, recipient_handle: handles[1] });
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 3}`);
    const received = incoming(expert).getByRole("listitem");
    await expect(received).toHaveCount(1);
    for (const line of [`From: ${handles[0]}`, `Question: ${expertQuestion}`, `Reason: ${expertReason}`, `Visible to: you and ${handles[0]} only`]) await expect(received.getByText(line, { exact: true })).toBeVisible();
    const read = await delivered;
    expect(Object.keys(read.items[0]).sort()).toEqual(incomingKeys);
    for (const secret of [session.session_id, session.turns[0].turn_id, second.session.turns[1].turn_id, variant]) expect(read.text).not.toContain(secret);
    const requestRead = await requested;
    expect(requestRead.list.items.find(item => item.reason === reasons.incoming)).toMatchObject({
      category: "expert_requests", importance: "normal", impact: `${handles[0]} is waiting for your answer.`, action: `Answer it or tell ${handles[0]} you cannot answer.`,
      links: [{ label: "Open the request", anchor: `incoming-expert-question-${sent.request_id}` }], read: false, announce: expect.any(Boolean),
    });
    expect(attentionReasons(requestRead.list)).toEqual([reasons.incoming, dissent].sort());
    for (const secret of [expertQuestion, expertReason, question, variant, session.session_id]) expect(requestRead.text).not.toContain(secret);

    // The expert answers after its preview; the requester sees it attributed and never as understanding.
    const answer = `Expert answer ${unique}`;
    const answered = attentionRead<AttentionList>(owner, topic, list => list.items.some(item => item.reason === reasons.answered));
    const finished = attentionRead<AttentionList>(expert, topic, list => list.items.every(item => item.category !== "expert_requests"));
    await answerExpertRequest(expert, sent, answer, handles[0]);
    const item = sentItem(owner, expertQuestion);
    await expect(item.getByText(`Answered by ${handles[1]}.`, { exact: true })).toBeVisible();
    await expect(sentAnswerLabel(owner, sent)).toHaveText(`Expert answer by ${handles[1]} · not your understanding check`);
    await expect(item.getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    const ownerRead = await answered;
    expect(ownerRead.list.items.find(entry => entry.reason === reasons.answered)).toMatchObject({
      impact: "An expert answer is available to you. It is not your understanding check.", action: "Read the answer.",
      links: [{ label: "Open your request", anchor: `sent-expert-question-${sent.request_id}` }],
    });
    expect(attentionReasons(ownerRead.list)).toEqual([reasons.answered, dissent].sort());
    await expect.poll(() => attentionText(owner)).not.toContain(answer);
    expect(attentionReasons((await finished).list)).toEqual([dissent]);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 3}`);
    await expect(remaining(expert)).toHaveText(`Remaining questions: ${questionLimit}`);
    await noUnderstanding(owner);
    await noUnderstanding(expert);

    // Reuse is limited to the two parties: the owner is offered the answer, the composer offers nothing for the bystander.
    const found = await findExpertAnswers<AnswerCandidate>(owner, expertQuestion.toLowerCase());
    expect(found).toEqual([{ request_id: sent.request_id, source: "answer_to_you", author: handles[1], requester: "You", question: expertQuestion, answer, context_topic_version: expect.any(Number), changed_context: [] }]);
    const reuse = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("read_expert_answer_candidate"));
    await expertReuse(owner).getByRole("button", { name: "Use this answer", exact: true }).click();
    const reused = await (await reuse).json();
    expect(reused).toMatchObject({ request_id: sent.request_id, author: handles[1], question: expertQuestion, answer });
    await expect(reusedExpert(owner, handles[1]).getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 3}`);
    const opened = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
    await expertOpener(owner, 1).click();
    expect((await opened).ok()).toBe(true);
    const toBystander = await lookupExpertAnswers<AnswerCandidate>(owner, body => body.question === expertQuestion && body.recipient_id === fixture.consultantId, async () => {
      const chooser = composer(owner).getByRole("form", { name: "Expert request", exact: true });
      await chooser.getByRole("radio", { name: handles[2], exact: true }).check();
      await chooser.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(expertQuestion);
    });
    expect(toBystander).toEqual([]);
    await expect(composer(owner).locator('[aria-labelledby="composer-expert-reuse-heading"]')).toHaveCount(0);
    await composer(owner).getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(composer(owner)).toHaveCount(0);

    // Fence: a later public material proves the expert exchange was already judged for the bystander.
    const fenceRead = attentionRead<AttentionList>(bystander, topic, () => true, 30_000);
    const fenceTitle = `Fence material ${unique}`;
    register(fixture.directory, topic, fenceTitle);
    await expect.poll(async () => (await events(bystander)).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === topic)).toBe(true);
    for (const kind of ["expert_request", "ai_session", "share"]) expect(await kinds(bystander)).not.toContain(kind);
    const bystanderRead = await fenceRead;
    expect(attentionReasons(bystanderRead.list)).toEqual([dissent]);
    for (const secret of [sent.request_id, expertQuestion, expertReason, answer]) expect(bystanderRead.text).not.toContain(secret);
    // The fence material is on the evidence and claims area; the incoming requests are on the overview.
    await goToArea(bystander, "evidence");
    await expect(bystander.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    await goToArea(bystander, "overview");
    await expect(incoming(bystander)).toHaveCount(0);
    const secrets = [question, variant, marker, expertQuestion, expertReason, answer, session.session_id, sent.request_id];
    await noLeaks(bystander, secrets);
    expect(await findExpertAnswers<AnswerCandidate>(owner, expertQuestion)).toEqual([{ ...found[0], changed_context: ["material"] }]);
    await expect(expertReuse(owner).getByText("Context changed since this answer: material", { exact: true })).toBeVisible();

    // The bystander looks up the same questions and finds nothing; the lookup text is their own input.
    await openSession(bystander);
    await chooseFacilitationMode(bystander, "clarification");
    expect(await findReuseCandidates<Candidate>(bystander, question)).toEqual([]);
    await expect(reuseCandidates(bystander)).toHaveCount(0);
    expect(await findExpertAnswers<AnswerCandidate>(bystander, expertQuestion)).toEqual([]);
    await noLeaks(bystander, [marker, answer, expertReason, variant]);

    // The expert never sees the owner's second Q&A or the session.
    await noLeaks(expert, [variant, session.session_id, sent.source_turn_id]);
    for (const page of fixture.pages) await noUnderstanding(page);
  } finally { await fixture.close(); }
});

test("a breadth and depth check's private questions hold only their owner's alignment until changed evidence makes them stale and then revoked", async ({ browser }) => {
  const fixture = await setup(browser);
  try {
    const [owner, expert, bystander] = fixture.pages;
    const { unique, topic } = fixture;
    await openSession(owner);
    await chooseFacilitationMode(owner, "clarification");
    const question = `How firm is the pilot evidence ${unique}`;
    await askPrivately<Session>(owner, question);
    await goToArea(owner, "understanding");
    const v = await topicVersion(owner);

    // A check with one requested area proposes two private questions and spends one question. (The area move kept the panel open.)
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    await openCheckForm(owner);
    await checkForm(owner).getByRole("button", { name: "Add area", exact: true }).click();
    await checkForm(owner).getByLabel("Area 1", { exact: true }).fill(`Pilot scope ${unique}`);
    const { response: checked } = await runBreadthDepthCheck<CheckPayload, Session>(owner);
    expect(checked.remaining).toBe(questionLimit - 2);
    const check = checked.breadth_depth_checks![0];
    expect(check.proposals).toEqual({ status: "current", questions: ownerProposals, replaces_current: false });
    await expect(latestCheck(owner)).toHaveCount(0);

    // Adopting both (one edited) spends nothing and shows the set only to its owner.
    const review = await openReview(proposalsOf(owner, 1), "Review proposed questions");
    const ownerQuestion = `Owner question ${unique}`;
    await review.getByLabel("Question 1", { exact: true }).fill(ownerQuestion);
    const adoption = await adoptKeyQuestions<AdoptPayload, Session>(owner, review);
    expect(adoption.response.remaining).toBe(questionLimit - 2);
    expect(adoption.response.breadth_depth_checks![0].proposals!.adopted_for_topic_version).toBe(v);
    await expect(proposalsOf(owner, 1).getByRole("status")).toHaveText(`Added 2 question(s) to your understanding check for Topic v${v}.`);
    await expect(privateBlock(owner).getByText(`For Topic v${v}, from your breadth and depth check 1.`, { exact: true })).toBeVisible();

    // No shared key question exists: the private set alone is checked. One unmarked point holds alignment.
    let understandingForm = await form(understanding(owner), "Check understanding");
    await expect(understandingForm.getByRole("group", { name: privateLegend, exact: true })).toBeVisible();
    for (const point of [costPoint, ...recordPoints]) {
      await toStepShowing(understandingForm, understand(understandingForm, point));
      await expect(understand(understandingForm, point)).not.toBeChecked();
      await expect(disagree(understandingForm, point)).not.toBeChecked();
    }
    const ownerAnswer = `Owner answer ${unique}`;
    const secondAnswer = `Second answer ${unique}`;
    await answerQuestion(understandingForm, ownerQuestion, ownerAnswer);
    await answerQuestion(understandingForm, recordQuestion, secondAnswer);
    await markPoint(understandingForm, costPoint, "understood");
    await markPoint(understandingForm, recordPoints[0], "understood");
    const heldReason = `Held for an unmarked point ${unique}`;
    await fillCheckReason(understandingForm, heldReason);
    const held = await submitUnderstanding<AlignmentAction>(owner, understandingForm);
    expect(held.personal!.answers.map(entry => entry.marks)).toEqual([["understood"], ["understood", "unmarked"]]);
    await expect(latestCheck(owner).locator("p").first()).toHaveText(`Not aligned yet at Topic v${v}: 1 key question(s) unanswered or marked as not understood.`);
    await expect(latestCheck(owner).getByText("Not marked", { exact: true })).toHaveCount(1);

    // Marking every point, one as disagreement, aligns; the bystander's unresolved objection does not matter. (The confirmed check closed the form.)
    understandingForm = await form(understanding(owner), "Check understanding");
    await answerQuestion(understandingForm, ownerQuestion, ownerAnswer);
    await answerQuestion(understandingForm, recordQuestion, secondAnswer);
    await markPoint(understandingForm, costPoint, "disagree");
    for (const point of recordPoints) await markPoint(understandingForm, point, "understood");
    const alignedReason = `Aligned with a disagreement ${unique}`;
    await fillCheckReason(understandingForm, alignedReason);
    const aligned = await submitUnderstanding<AlignmentAction>(owner, understandingForm);
    expect(aligned.personal!.answers.map(entry => entry.marks)).toEqual([["disagree"], ["understood", "understood"]]);
    await expect(latestCheck(owner).locator("p").first()).toHaveText(`Aligned at Topic v${v}.`);
    await expect(latestCheck(owner).getByText("Disagreement you marked does not hold your alignment.", { exact: true })).toBeVisible();
    await expect(latestCheck(owner).getByText("You marked: I disagree or have an objection", { exact: true })).toHaveCount(1);
    await goToArea(owner, "decision");
    await expect(decisionPanel(owner).getByRole("heading", { name: noDecision, exact: true })).toBeVisible();
    await goToArea(owner, "understanding");

    // Revised cited evidence: the answer, proposals, set and attention items all go stale without a reload.
    const ownerChanged = attentionRead<AttentionList>(owner, topic, list => {
      const found = attentionReasons(list);
      return found.includes(reasons.claimChanged) && found.some(reason => reason.startsWith(`The topic changed after your understanding check at Topic v${v} (`));
    }, 30_000);
    const expertRead = attentionRead<AttentionList>(expert, topic, () => true, 30_000);
    const bystanderRead = attentionRead<AttentionList>(bystander, topic, () => true, 30_000);
    workbench(fixture.directory, topic, handles[0], { ReviseMaterial: { material_id: fixture.material, version: 1, filename: "evidence.md", body: `# Pilot evidence v2 ${unique}`, reason: `Pilot evidence revised ${unique}` } });
    await expectTopicVersion(understanding(owner), v + 1, { timeout: 30_000 });
    await expect(qaArticle(owner, question)).toContainText(staleAnswer, { timeout: 30_000 });
    await expect(proposalsOf(owner, 1).getByText(staleProposals, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(proposalsOf(owner, 1).getByRole("button")).toHaveCount(0);
    await expect(privateBlock(owner).getByText(staleSet, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(privateBlock(owner).locator("ol")).toHaveCount(0);
    // No shared key question and no current private set: nothing is left to check against, so the opener says why and does not open.
    const staleCheck = formOpener(understanding(owner), "Check understanding");
    await expect(staleCheck).toHaveAttribute("aria-disabled", "true");
    await expect(staleCheck).toHaveAccessibleDescription("Add a key question before checking understanding.");
    await expect(understanding(owner).getByRole("group", { name: privateLegend, exact: true })).toHaveCount(0);
    await expect(latestCheck(owner).locator("p").first()).toHaveText(`Aligned at Topic v${v}.`);
    // The attention list is on the overview.
    await goToArea(owner, "overview");
    const ownerList = (await ownerChanged).list;
    const outdated = attentionReasons(ownerList).find(reason => reason.startsWith(`The topic changed after your understanding check at Topic v${v} (`))!;
    expect(attentionReasons(ownerList)).toEqual([reasons.claimChanged, outdated, dissent].sort());
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    await chooseFacilitationMode(owner, "clarification");
    expect(await findReuseCandidates<Candidate>(owner, question)).toEqual([]);
    expect(attentionReasons((await expertRead).list)).toEqual([dissent]);
    expect(attentionReasons((await bystanderRead).list)).toEqual([dissent]);
    for (const page of [expert, bystander]) {
      await goToArea(page, "evidence");
      await expect(page.locator(`#${recordAnchor("material", fixture.material)}`)).toContainText("Version 2", { timeout: 30_000 });
    }
    const ownerSecrets = [question, ownerQuestion, areaQuestion, recordQuestion, costPoint, ...recordPoints, heldReason, alignedReason, ownerAnswer, secondAnswer, "Your private key questions", "Aligned at Topic", "Not aligned yet at Topic", "You marked:"];
    for (const page of [expert, bystander]) {
      await noLeaks(page, ownerSecrets);
      await noUnderstanding(page);
    }

    // Withdrawn cited evidence revokes them: no question text remains for the owner either, past answers stay.
    // The claim cites v1 of evidence that is both revised and withdrawn: the confirmed C2 priority (cited evidence changed before unavailable) keeps its reason, and the check now counts both changes.
    const outdatedTwice = `The topic changed after your understanding check at Topic v${v} (2 change(s)).`;
    await goToArea(owner, "understanding");
    const withdrawn = attentionRead<AttentionList>(owner, topic, list => attentionReasons(list).includes(outdatedTwice), 30_000);
    workbench(fixture.directory, topic, handles[0], { WithdrawMaterial: { material_id: fixture.material, reason: `Pilot evidence withdrawn ${unique}` } });
    await expect(proposalsOf(owner, 1).getByText(revokedProposals, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(proposalsOf(owner, 1).locator("li")).toHaveCount(0);
    await expect(proposalsOf(owner, 1).getByRole("button")).toHaveCount(0);
    await expect(privateBlock(owner).getByText(revokedSet, { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(privateBlock(owner).locator("ol")).toHaveCount(0);
    await expect(latestCheck(owner).locator("p").first()).toHaveText(`Aligned at Topic v${v}.`);
    await expect(latestCheck(owner).getByText("Question no longer available", { exact: true })).toHaveCount(2);
    await expect(latestCheck(owner).getByText(ownerAnswer, { exact: true })).toBeVisible();
    await noLeaks(owner, [ownerQuestion, areaQuestion, recordQuestion, costPoint, ...recordPoints]);
    await goToArea(owner, "overview");
    expect(attentionReasons((await withdrawn).list)).toEqual([reasons.claimChanged, outdatedTwice, dissent].sort());
    for (const page of fixture.pages) {
      await goToArea(page, "decision");
      await expect(decisionPanel(page).getByRole("heading", { name: noDecision, exact: true })).toBeVisible();
    }
  } finally { await fixture.close(); }
});

test("an exhausted session still adopts questions and receives an expert answer, a raised limit sends the held request from the originating session, and removing the expert hides it everywhere", async ({ browser }) => {
  const fixture = await setup(browser);
  try {
    const [owner, expert, bystander] = fixture.pages;
    const { unique, topic } = fixture;
    await probe(expert);
    await probe(bystander);
    for (const page of [expert, bystander]) {
      await expect.poll(async () => (await events(page)).length).toBe(1);
      expect((await events(page))[0].notification).toMatchObject({ kind: "resync", topic_id: null });
    }
    const beforeSend = (await events(expert))[0].id;

    // The first request is sent from a session with questions left.
    await openSession(owner);
    await chooseFacilitationMode(owner, "clarification");
    const budget = `Budget question ${unique}`;
    const { session } = await askPrivately<Session>(owner, budget);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    const first = { question: `First expert question ${unique}`, reason: `First expert reason ${unique}`, answer: `First expert answer ${unique}` };
    await composeExpertRequest(owner, 1, handles[1], first.question, first.reason);
    await expect(requestPreview(owner).locator("p").last()).toHaveText(`Sending uses 1 of the ${questionLimit - 1} questions left in this private session.`);
    const firstDelivered = incomingRead<Incoming>(expert, topic, items => items.length === 1);
    const { sent: firstSent } = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);
    expect(firstSent).toMatchObject({ status: "pending", recipient_can_see: true });
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await firstDelivered;
    await expect(incoming(expert).getByRole("listitem")).toHaveCount(1);

    // Spending the rest on questions and one check exhausts the session.
    for (let index = 1; index <= questionLimit - 3; index += 1) await askPrivately<Session>(owner, `Further question ${index} ${unique}`);
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    await openCheckForm(owner);
    const { response: checked } = await runBreadthDepthCheck<CheckPayload, Session>(owner);
    expect(checked.remaining).toBe(0);
    await expect(sessionStatus(owner, "Question budget exhausted. Unresolved questions remain.")).toBeVisible();
    await expect(askButton(owner)).toBeDisabled();
    await expect(checkOpener(owner)).toBeDisabled();
    await expect(await openFacilitationMode(owner)).toBeDisabled();

    // Adopting the proposals is not asking: it still works and spends nothing.
    await goToArea(owner, "understanding");
    const v = await topicVersion(owner);
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");
    const review = await openReview(proposalsOf(owner, 1), "Review proposed questions");
    const adoption = await adoptKeyQuestions<AdoptPayload, Session>(owner, review);
    expect(adoption.response.remaining).toBe(0);
    await expect(proposalsOf(owner, 1).getByRole("status")).toHaveText(`Added 2 question(s) to your understanding check for Topic v${v}.`);
    await expect(privateBlock(owner).getByText(costQuestion, { exact: true })).toBeVisible();
    await noUnderstanding(owner);
    await goToArea(owner, "overview");
    await expect(privatePanelToggle(owner)).toHaveAttribute("aria-expanded", "true");

    // A request that cannot be sent is saved as unresolved and never reaches the expert.
    const second = { question: `Second expert question ${unique}`, reason: `Second expert reason ${unique}` };
    await composeExpertRequest(owner, 1, handles[1], second.question, second.reason);
    await expect(requestPreview(owner).locator("p").last()).toHaveText("Not sent now: your question limit is used up. It will be saved as unresolved until you send it later.");
    const { sent: blocked } = await sendExpertRequest<CreateRequest, ExpertRequest>(owner);
    expect(blocked).toMatchObject({ status: "unresolved", blocked_by: "question_limit", recipient_can_see: false, question: second.question });
    expect(blocked.sent_at_micros).toBeUndefined();
    await expect(sentList(owner).getByRole("status")).toHaveText("Request saved as unresolved; it was not sent.");
    const held = sentItem(owner, second.question);
    await expect(held.locator("p").last()).toHaveText("Unresolved — not sent because the question limit is used up. After an admin raises the limit and you resume the session, send it.");
    await expect(held.getByRole("button", { name: "Send now", exact: true })).toHaveCount(0);
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");

    // Fence: a later public material proves the held request reached nobody.
    const fenceTitle = `Fence material ${unique}`;
    register(fixture.directory, topic, fenceTitle);
    for (const page of [expert, bystander]) {
      await goToArea(page, "evidence");
      await expect(page.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
      await expect.poll(async () => (await events(page)).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === topic)).toBe(true);
      await goToArea(page, "overview");
    }
    expect((await kinds(expert)).filter(kind => kind === "expert_request")).toHaveLength(1);
    expect(await kinds(expert)).not.toContain("ai_session");
    for (const kind of ["expert_request", "ai_session"]) expect(await kinds(bystander)).not.toContain(kind);
    await expect(incoming(expert).getByRole("listitem")).toHaveCount(1);
    await expect(incoming(expert).getByText(`Question: ${second.question}`, { exact: true })).toHaveCount(0);

    // The expert answers the exhausted requester's first request; it still arrives live.
    const answered = attentionRead<AttentionList>(owner, topic, list => list.items.some(item => item.reason === reasons.answered));
    await answerExpertRequest(expert, firstSent, first.answer, handles[0]);
    await answered;
    const firstItem = sentItem(owner, first.question);
    await expect(firstItem.getByText(`Answered by ${handles[1]}.`, { exact: true })).toBeVisible();
    await expect(firstItem.getByText(`Answer: ${first.answer}`, { exact: true })).toBeVisible();
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");

    // Raising the limit pauses the session; resuming makes the held request sendable and lists it as unsent.
    run(["admin", "session-limit", "--session", session.session_id, "--limit", String(questionLimit + 2), "--actor-id", fixture.ownerId]);
    await expect(held.locator("p").last()).toHaveText("Unresolved — not sent because the session is paused. Resume the session, then send it.", { timeout: 30_000 });
    await expect(sessionStatus(owner, "The session is paused. Resume to continue asking questions.")).toBeVisible();
    await expect(remaining(owner)).toHaveText("Remaining questions: 2");
    await expect(askButton(owner)).toBeDisabled();
    const unsent = attentionRead<AttentionList>(owner, topic, list => list.items.some(item => item.reason === reasons.unsent));
    const resumed = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("resume_topic_ai_session"));
    await privatePanel(owner).getByRole("button", { name: "Resume session", exact: true }).click();
    expect((await resumed).ok()).toBe(true);
    await expect(held.locator("p").last()).toHaveText("Unresolved — ready to send.");
    await expect(askButton(owner)).toBeEnabled();
    const unsentItem = (await unsent).list.items.find(item => item.reason === reasons.unsent);
    expect(unsentItem).toMatchObject({ category: "expert_requests", impact: `${handles[1]} has not received it.`, action: "Send it from your private session." });

    // Sending debits the originating session and reaches the expert live; the unsent item ends.
    const bothDelivered = incomingRead<Incoming>(expert, topic, items => items.length === 2);
    const sentNow = attentionRead<AttentionList>(owner, topic, list => !list.items.some(item => item.reason === reasons.unsent));
    const [send] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("send_expert_request")),
      held.getByRole("button", { name: "Send now", exact: true }).click(),
    ]);
    expect(send.ok()).toBe(true);
    expect(send.request().postDataJSON()).toEqual({ session_id: session.session_id, request_id: blocked.request_id, command_id: commandId });
    expect(await send.json()).toMatchObject({ request_id: blocked.request_id, status: "pending", recipient_can_see: true });
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    await expect(held.locator("p").last()).toHaveText(pendingVisible);
    await bothDelivered;
    await sentNow;
    await expect(incoming(expert).getByRole("listitem")).toHaveCount(2);
    await expect(incoming(expert).getByText(`Question: ${second.question}`, { exact: true })).toBeVisible();
    await expect.poll(async () => (await kinds(expert)).filter(kind => kind === "expert_request").length).toBeGreaterThanOrEqual(2);

    // Removing the expert hides the request, its answer and its attention item from everyone.
    const removed = attentionRead<AttentionList>(owner, topic, list => attentionReasons(list).join() === dissent, 30_000);
    fixture.removeExpert();
    await expect(expert.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible({ timeout: 30_000 });
    await removed;
    await expect(firstItem.getByText("Answered — this answer is no longer available.", { exact: true })).toBeVisible({ timeout: 30_000 });
    await expect(firstItem).not.toContainText(first.answer);
    await expect(sentAnswerLabel(owner, firstSent)).toHaveCount(0);
    await expect(held.locator("p").first()).toHaveText("To: a former topic member");
    await expect(held.locator("p").last()).toHaveText(pendingHidden);
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    expect(await findExpertAnswers<AnswerCandidate>(owner, first.question)).toEqual([]);
    await goToArea(owner, "understanding");
    await expect(privateBlock(owner)).toContainText(new RegExp(`Your private key questions were for Topic v${v}; the topic is now at v\\d+\\.`), { timeout: 30_000 });
    await noLeaks(owner, [first.answer]);

    // The removed expert's notification replay carries no expert request or session notification.
    await probe(expert, beforeSend);
    await expect.poll(async () => (await kinds(expert)).filter(kind => kind === "access_recheck").length).toBeGreaterThanOrEqual(2);
    expect((await events(expert))[0].notification.kind).toBe("access_recheck");
    for (const kind of ["expert_request", "ai_session"]) expect(await kinds(expert)).not.toContain(kind);
    await noLeaks(expert, [first.question, first.reason, first.answer, second.question, second.reason]);

    // The bystander never learned of any of it.
    await goToArea(bystander, "evidence");
    await expect(bystander.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    await goToArea(bystander, "overview");
    await expect(incoming(bystander)).toHaveCount(0);
    await noLeaks(bystander, [budget, first.question, first.reason, first.answer, second.question, second.reason, costQuestion, recordQuestion, session.session_id]);
    await noUnderstanding(bystander);
  } finally { await fixture.close(); }
});

async function setup(browser: Browser) {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-epic-depth-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const key = `epic-depth-${unique}`;
    const title = `Epic facilitation depth ${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [{
      key, owner: handles[0], title, purpose: "Clarify a pilot decision with facilitation modes, experts and personal checks", members: [handles[1], handles[2]],
      related: [{ handle: handles[1], reason: `Reviews pilot evidence ${unique}` }, { handle: handles[2], reason: `Reviews pilot costs ${unique}` }],
    }];
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted the epic topic");
    const accountId = (handle: string): string => {
      const id = seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
      if (!id) throw new Error(`Seed CLI omitted ${handle}`);
      return id;
    };
    const ownerId = accountId(handles[0]);
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action);
    // The owner's uncertainty claim cites the evidence, so its revision stales both the answers and the check.
    const material = as(handles[0], { RegisterMaterial: { filename: "evidence.md", title: `Pilot evidence ${unique}`, body: `# Pilot evidence ${unique}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    as(handles[0], { RecordClaim: { body: `The pilot evidence supports a May start ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } });
    const disputed = as(handles[0], { RecordClaim: { body: `Pilot costs are covered ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } }).target_id;
    const objection = as(handles[2], { RaiseObjection: { claim_id: disputed, version: 1, cited_evidence: null, reason: `The cost sample is too small ${unique}` } }).target_id;
    as(handles[0], { MaintainObjection: { objection_id: objection, version: 1, known_reason: `The owner keeps the claim ${unique}` } });
    as(handles[0], { ResolveObjection: { objection_id: objection, version: 2, claim_version: 1, status: "Unresolved", known_reason: null, state: "Uncertainty", evidence: [], condition: null, result: `Members still disagree ${unique}` } });
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await openTopic(page, topic);
      // The one item is the overview's whole list and its next step, marked so.
      await expect(attentionItems(page)).toHaveCount(1);
      const first = nextStep(page);
      await expect(first).toHaveCount(1);
      await expectNextStep(page, (await first.getAttribute("data-item-key"))!);
      await expect(itemLines(first).first()).toHaveText(dissentHeading);
      await expect(first.getByText(`Reason: ${dissent}`, { exact: true })).toBeVisible();
    }
    return {
      directory, unique, title, topic, ownerId, expertId: accountId(handles[1]), consultantId: accountId(handles[2]), material, pages, as,
      removeExpert: () => run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[1]]),
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}
