import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page } from "@playwright/test";
import {
  adoptKeyQuestions, answerMarker, answeredSession, ask, askButton, askSession, automaticAnswerForm, automaticAsNewCommand, automaticField, automaticOpenMark, automaticQuestionItem, automaticQuestionItems,
  automaticQuestions, automaticRequestOf, checkOpener, openPrivateTools, automaticRunItem, automaticRunItems, automaticSession, automaticSettingsLink, checkForm, claimAdoptionNotice, claimAiOrigin,
  claimAiOrigins, claimDraftCitationRows, claimDraftItem, claimDraftItems, claimDraftProvenance, claimDraftRequestOf, claimDraftReviewButton, claimDraftSession,
  claimDraftSource, claimDraftText, claimDrafts, claimFormElement, countPosts, expectAutomatic, expectAutomationPanel, expectContentFreeProgress, goToArea, jobDirectly,
  jobRefusal, kinds, latestCheck, noLeaks, noUnderstanding, openAutomationPolicy, openCheckForm, openEvidence, openMembersFixture, openPrivatePanel, openReview,
  openSession, privateBlock, privatePanel, privateSession, probeLive, progressElapsed, progressLog, progressStatus, proposalsOf, publicFence, questionInput, remaining,
  requestClaimDraft, resumeAiSession, routes, run as runCli, runBreadthDepthCheck, seedTopicAccounts, sessionStatus, signInMembers, startAutomatic, startAutomaticButton,
  stopAutomatic, submitClaimDraft, topicVersion, watchExternalRequests, workbench, workbenchValue, registerMaterial,
} from "./support";
import type { AutomaticSession, ClaimDraftRead, MembersFixture } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 4) throw new Error("Epic integration scenarios require IDEAPOT_QUESTION_LIMIT >= 4");

// The test-kit server (AI_TEST_SCENARIO=fixed-answer) holds each stage of a job whose probe carries this marker for 1.2 s: a question's own text,
// a check's area name, and for a claim draft request and an automatic start the topic's title (crates/server/src/test_model.rs).
const SLOW_STAGES = "[ip-test:slow-stages]";
// The stage sentences in the order a job enters them (crates/web/src/i18n/en.rs); the wire's codes (crates/wire/src/progress.rs).
const askStages = ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the answer"];
const checkStages = ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the check"];
const draftStages = ["Checking the selected sources", "Waiting for the AI to draft a claim", "Checking citations and saving the private draft"];
const automaticStages = ["Gathering the topic context", "Waiting for the AI model", "Checking and saving the automatic question"];
const stageCodes = ["ContextAssembly", "ModelWait", '"Recording"', "PrivateQuestion", "elapsed_s"];
// The fake model's designated proposals of a check (crates/server/src/test_model.rs) and its automatic question and reason.
const areaQuestion = "How would you explain requested area 1 in your own words?";
const recordQuestion = "Which record would most change your understanding of this topic?";
const costPoint = "The records you can access do not show operating cost as settled.";
const recordPoints = ["The records you can access describe the pilot as limited to two teams.", "No record you can access gives a final rollout date."];
const ownerProposals = [
  { proposal: 1, question: areaQuestion, misunderstandings: [costPoint] },
  { proposal: 2, question: recordQuestion, misunderstandings: recordPoints },
];
const questionText = /^Synthetic automatic question: what is still unclear about /;
const reasonText = /^Synthetic reason: the recorded context of /;

type Limited = { session_id: string; remaining: number; question_limit: number; questions_used: number; exhausted: boolean; resumed: boolean };
type Asked = Limited & { turns: { question: string; answer: { evidence: string[] } }[] };
type Check = { check_id: string; proposals?: { status: string; questions: unknown[]; adopted_for_topic_version?: number; replaces_current: boolean } };
type Checked = Limited & { breadth_depth_checks?: Check[] };
type CheckPayload = { request: { session_id: string; command_id: string; areas: { label: string; importance: string }[] } };
type AdoptPayload = { request: { session_id: string; command_id: string; check_id: string; questions: { proposal: number; question: string }[] } };
type Drafted = Limited & { claim_drafts?: ClaimDraftRead[] };
type Automatic = Limited & AutomaticSession;

type World = { fixture: MembersFixture; topic: string; ownerId: string; watched: () => string[] };

/**
 * One topic owned by tracer_owner with tracer_observer (a related member) and tracer_consultant (an unrelated member), processing approved for this
 * topic alone (it is the only seed of the test), and the origins each page asks are collected from the first load. `mark` joins the topic's title.
 */
async function seedWorld(browser: Browser, label: string, mark: string): Promise<World> {
  const fixture = await openMembersFixture(browser, `epic-initiative-${label}`);
  try {
    const watched = watchExternalRequests(fixture.pages);
    const { unique } = fixture;
    const seeded = seedTopicAccounts(fixture.directory, `epic-initiative-${label}-${unique}`, {
      owner: handles[0], title: `Epic facilitation initiative ${label}${mark ? ` ${mark}` : ""} ${unique}`,
      purpose: "Show progress, adopt drafts and start automatic questions", members: [handles[1], handles[2]],
      related: [{ handle: handles[0], reason: `Owns the pilot ${unique}` }, { handle: handles[1], reason: `Reviews the pilot ${unique}` }],
    });
    return { fixture, topic: seeded.topic, ownerId: seeded.accountId(handles[0]), watched };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

/** Signs the three members in and opens the topic's evidence and claims area on each page, once. */
async function openPages({ fixture, topic }: World): Promise<Page[]> {
  await signInMembers(fixture.pages);
  for (const page of fixture.pages) await openEvidence(page, topic);
  return fixture.pages;
}

test("the requester sees each AI step in order while another member gets nothing, and adopting the proposed key questions is the only thing that records them", async ({ browser }) => {
  const world = await seedWorld(browser, "progress", "");
  const { fixture, topic } = world;
  try {
    const [owner, observer, consultant] = await openPages(world);
    const { unique, directory } = fixture;
    const others = [observer, consultant];
    // The other two members' own streams, proven live by their first frame before anything starts.
    for (const page of others) await openPrivatePanel(page);
    for (const page of others) await probeLive(page);
    await openSession(owner);
    const opened = (await privateSession<Limited>(owner))!;
    const limit = opened.question_limit;
    expect(limit).toBeGreaterThanOrEqual(4);
    expect(opened).toMatchObject({ remaining: limit, questions_used: 0 });
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit}`);
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;
    const askLogs = [await progressLog(owner), await progressLog(observer), await progressLog(consultant)];
    const otherAsks = others.map(page => countPosts(page, "ask_topic_ai"));

    // The private question: its stages in order for the requester; nothing of it on either other page while it runs or after.
    const question = `Which stage is the shared topic in ${SLOW_STAGES} ${unique}?`;
    await questionInput(owner).fill(question);
    const answered = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
    await askButton(owner).click();
    await expect.poll(async () => (await askLogs[0]()).includes(askStages[1])).toBe(true);
    for (const page of others) {
      await noLeaks(page, [question, ...askStages, ...stageCodes]);
      await expect(progressStatus(page)).toHaveText("");
    }
    const response = await answered;
    const asked = await askSession<Asked>(owner, response);
    await expect(progressStatus(owner)).toHaveText("");
    await expect(progressElapsed(owner)).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 1}`);
    expect(asked.remaining).toBe(limit - 1);
    expect(asked.turns.map(turn => turn.question)).toEqual([question]);
    expect(await askLogs[0]()).toEqual([...askStages, ""]);
    const answerSecret = answerMarker(asked);
    for (const page of others) await noLeaks(page, [question, answerSecret, ...askStages, ...stageCodes]);
    for (const index of [1, 2]) expect(await askLogs[index]()).toEqual([]);
    for (const posts of otherAsks) expect(posts()).toBe(0);

    // The same request sent directly as a new command: the frames carry codes and whole seconds only, the one Completed carries the result; it
    // uses one more question and neither page saw it.
    const sent = response.request();
    const body = sent.postDataJSON();
    const wired = `Which stages does the wire carry ${SLOW_STAGES} ${unique}?`;
    const command = randomUUID();
    const frames = await jobDirectly(owner, sent, { request: { ...body.request, command_id: command, question: wired } });
    expectContentFreeProgress(frames, "PrivateQuestion", ["ContextAssembly", "ModelWait", "Recording"], [wired, question, ...askStages, body.request.session_id, command, unique]);
    const wiredSession = answeredSession<Asked>(frames);
    expect(wiredSession.session_id).toBe(body.request.session_id);
    expect(wiredSession.turns.map(turn => turn.question)).toEqual([question, wired]);
    expect(wiredSession.remaining).toBe(limit - 2);
    expect(await askLogs[0]()).toEqual([...askStages, ""]);
    const wiredAnswerSecret = answerMarker({ turns: [wiredSession.turns[1]] });
    for (const page of others) await noLeaks(page, [question, wired, answerSecret, wiredAnswerSecret, ...askStages, ...stageCodes]);
    for (const index of [1, 2]) expect(await askLogs[index]()).toEqual([]);
    for (const posts of otherAsks) expect(posts()).toBe(0);

    // The breadth and depth check carrying the marker in its area name: its stages in order, one more question used, no proposal adopted yet.
    await goToArea(owner, "understanding");
    const version = await topicVersion(owner);
    await openCheckForm(owner);
    await checkForm(owner).getByRole("button", { name: "Add area", exact: true }).click();
    const area = `Pilot scope ${SLOW_STAGES} ${unique}`;
    await checkForm(owner).getByLabel("Area 1", { exact: true }).fill(area);
    const checkLog = await progressLog(owner, "breadth-depth");
    const running = runBreadthDepthCheck<CheckPayload, Checked>(owner);
    await expect.poll(async () => (await checkLog()).includes(checkStages[1])).toBe(true);
    for (const page of others) await noLeaks(page, [area, ...checkStages]);
    const { response: checked } = await running;
    expect(await checkLog()).toEqual([...checkStages, ""]);
    expect(checked.remaining).toBe(limit - 3);
    const check = checked.breadth_depth_checks![0];
    expect(check.proposals).toEqual({ status: "current", questions: ownerProposals, replaces_current: false });
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 3}`);

    // Reviewing and editing a proposal records nothing: no adoption sent, no private set, no understanding check, no claim; the cost is the check's one.
    const adoptions = countPosts(owner, "adopt_key_questions");
    const alignments = countPosts(owner, "submit_understanding");
    const review = await openReview(proposalsOf(owner, 1), "Review proposed questions");
    const ownerQuestion = `Owner question ${unique}`;
    await review.getByLabel("Question 1", { exact: true }).fill(ownerQuestion);
    await expect(review.getByLabel("Question 1", { exact: true })).toHaveValue(ownerQuestion);
    expect([adoptions(), alignments()]).toEqual([0, 0]);
    await expect(privateBlock(owner).locator("ol > li")).toHaveCount(0);
    await expect(latestCheck(owner)).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 3}`);
    const reviewing = await workbenchValue(owner, topic);
    expect(reviewing.value.claims).toEqual(claimsBefore);
    expect(reviewing.text).not.toContain(ownerQuestion);

    // The adoption command records exactly one private set and no alignment, stance, agreement or claim, and costs nothing.
    const adoption = await adoptKeyQuestions<AdoptPayload, Checked>(owner, review);
    expect(adoption.payload.request.check_id).toBe(check.check_id);
    expect(adoption.payload.request.questions).toEqual([{ proposal: 1, question: ownerQuestion }, { proposal: 2, question: recordQuestion }]);
    expect(adoption.response.remaining).toBe(limit - 3);
    expect(adoption.response.breadth_depth_checks![0].proposals!.adopted_for_topic_version).toBe(version);
    expect([adoptions(), alignments()]).toEqual([1, 0]);
    await expect(proposalsOf(owner, 1).getByRole("status")).toHaveText(`Added 2 question(s) to your understanding check for Topic v${version}.`);
    const mine = privateBlock(owner);
    await expect(mine.getByRole("heading", { name: "Your private key questions", exact: true })).toHaveCount(1);
    await expect(mine.getByText(`For Topic v${version}, from your breadth and depth check 1.`, { exact: true })).toBeVisible();
    await expect(mine.locator("ol > li")).toHaveCount(2);
    await expect(mine.locator("ol > li").first().locator("p").first()).toHaveText(ownerQuestion);
    await expect(latestCheck(owner)).toHaveCount(0);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 3}`);
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    await noUnderstanding(owner);

    // A public fence proves the others' pages judged everything above: no proposal, set, alignment, question, answer, stage or identifier on them.
    await publicFence(directory, topic, `Fence material ${unique}`, others);
    const secrets = [question, wired, answerSecret, wiredAnswerSecret, area, ownerQuestion, areaQuestion, recordQuestion, costPoint, ...recordPoints, ...askStages, ...checkStages, ...stageCodes, body.request.session_id,
      check.check_id, "Your private key questions", "Proposed key questions for you", "Edited by you from an AI proposal"];
    for (const page of others) {
      expect(await kinds(page)).not.toContain("ai_session");
      await goToArea(page, "understanding");
      await noLeaks(page, secrets);
      await expect(privateBlock(page).locator("ol > li")).toHaveCount(0);
      await noUnderstanding(page);
      await noLeaks(page, secrets);
      expect((await workbenchValue(page, topic)).value.claims).toEqual(claimsBefore);
    }
    await noUnderstanding(owner);
    const spent = (await privateSession<Limited>(owner))!;
    expect(spent).toMatchObject({ remaining: limit - 3, questions_used: 3 });
    expect(world.watched()).toEqual([]);
  } finally {
    await fixture.close();
  }
});

test("a claim draft records nothing until the owner chooses its form and state and submits it, and then it is a human claim that began as an AI draft", async ({ browser }) => {
  const world = await seedWorld(browser, "claim-draft", SLOW_STAGES);
  const { fixture, topic } = world;
  try {
    const { unique, tag, directory } = fixture;
    // One citable topic-wide material and one human claim, registered through the CLI before the pages open.
    const shared = { title: `Interview log ${tag}`, body: `가나다 ${tag} Interviews found the intake form slow ${unique}` };
    const materialId = registerMaterial(directory, topic, handles[0], { filename: `interview-${tag}.md`, title: shared.title, body: shared.body, audience: "Topic members" }).target_id;
    const baselineClaim = workbench(directory, topic, handles[0], { RecordClaim: {
      body: `Baseline human claim ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null,
    } }).target_id;
    const [owner, observer, consultant] = await openPages(world);
    const others = [observer, consultant];
    for (const page of others) await probeLive(page);
    await openSession(owner);
    const opened = (await privateSession<Limited>(owner))!;
    const limit = opened.question_limit;
    expect(limit).toBeGreaterThanOrEqual(4);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit}`);
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;
    expect(claimsBefore.map(claim => claim.claim_id)).toEqual([baselineClaim]);
    const baseline = claimsBefore[0];
    expect(baseline.ai_proposed ?? false).toBe(false);
    const alignments = countPosts(owner, "submit_understanding");

    // One explicit request from exactly the chosen source version: its stages in order for the owner, nothing of it on the other pages.
    await expect(claimDraftItems(owner)).toHaveCount(0);
    await claimDraftSource(owner, shared.title).check();
    const draftLog = await progressLog(owner, "claim-draft");
    const sent = await requestClaimDraft(owner);
    await expect.poll(async () => (await draftLog()).includes(draftStages[1])).toBe(true);
    for (const page of others) await noLeaks(page, [...draftStages, ...stageCodes]);
    const session = await claimDraftSession<Drafted>(owner, sent.response);
    expect(await draftLog()).toEqual([...draftStages, ""]);
    const request = claimDraftRequestOf(sent.payload);
    expect(Object.keys(request).sort()).toEqual(["command_id", "materials", "session_id"]);
    expect(request.materials).toEqual([{ material_id: materialId, version: 1 }]);
    expect(request.session_id).toBe(session.session_id);
    expect(session.remaining).toBe(limit - 1);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 1}`);

    // The stored private draft: the exact version and byte range of one excerpt, no human claim, and how to read it.
    expect(session.claim_drafts).toHaveLength(1);
    const draft = session.claim_drafts![0];
    expect(draft.text).toBeTruthy();
    expect(draft.inputs_used).toBe(1);
    expect(draft.topic_recordable).toBe(true);
    expect(draft.citations).toHaveLength(1);
    const [cite] = draft.citations;
    expect(cite.material).toEqual({ material_id: materialId, version: 1 });
    expect(shared.body.startsWith(cite.excerpt)).toBe(true);
    expect(Buffer.from(shared.body).subarray(cite.start_byte, cite.end_byte).toString()).toBe(cite.excerpt);
    const item = claimDraftItem(owner, draft.proposal_id);
    await expect(item).toHaveAttribute("data-claim-draft-status", "current");
    await expect(item).toHaveAttribute("data-topic-recordable", "true");
    await expect(claimDraftProvenance(owner, draft.proposal_id)).toBeVisible();
    await expect(claimDraftText(owner, draft.proposal_id)).toHaveText(draft.text!);
    await expect(claimDraftCitationRows(owner, draft.proposal_id)).toHaveCount(1);
    await expect(claimDraftCitationRows(owner, draft.proposal_id).first()).toContainText(shared.title);
    await expect(claimDraftCitationRows(owner, draft.proposal_id).first()).toContainText(cite.excerpt);
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);

    // A public fence proves the other members' pages judged the draft: no draft, stage or identifier on them and still only the human claim.
    await publicFence(directory, topic, `Fence material ${unique}`, others);
    const secrets = [draft.text!, draft.proposal_id, session.session_id, ...draftStages, ...stageCodes];
    for (const page of others) {
      expect(await kinds(page)).not.toContain("ai_session");
      await expect(claimDraftItems(page)).toHaveCount(0);
      await noLeaks(page, secrets);
      expect((await workbenchValue(page, topic)).value.claims.map(claim => claim.claim_id)).toEqual([baselineClaim]);
      expect(await privateSession<Limited>(page)).toBeNull();
    }

    // Reviewing only fills the existing claim form; the form and the state stay for the person to choose, and still no claim is recorded.
    await claimDraftReviewButton(owner, draft.proposal_id).click();
    const record = claimFormElement(owner);
    await expect(record.getByLabel("Claim body", { exact: true })).toHaveValue(draft.text!);
    await expect(record.getByLabel("Contribution form", { exact: true })).toHaveValue("");
    await expect(record.getByLabel("Verification state", { exact: true })).toHaveValue("");
    await expect(record.getByLabel(`${shared.title} v1`, { exact: true })).toBeChecked();
    await expect(claimAdoptionNotice(owner)).toBeVisible();
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    for (const page of others) expect((await workbenchValue(page, topic)).value.claims).toEqual(claimsBefore);
    await expect(claimAiOrigins(owner)).toHaveCount(0);

    // The person writes the body and chooses the form and the state, and submits the existing form: exactly one new claim, marked as started from
    // an AI draft, and no budget used.
    const edited = `Intake slows the pilot (human wording ${unique})`;
    const { adoption } = await submitClaimDraft(owner, { body: edited, form: "Insight", state: "Uncertainty" });
    expect(Object.keys(adoption.action)).toEqual(["AdoptClaimDraft"]);
    expect(adoption.topic_id).toBe(topic);
    expect(adoption.action.AdoptClaimDraft).toMatchObject({
      session_id: session.session_id, proposal_id: draft.proposal_id,
      claim: { body: edited, form: "Insight", state: "Uncertainty", evidence: [{ material_id: materialId, version: 1 }], condition: null, scope: null, review_result: null },
    });
    await expect(claimAiOrigins(owner)).toHaveCount(1);
    const claims = (await workbenchValue(owner, topic)).value.claims;
    expect(claims).toHaveLength(2);
    const adopted = claims.find(claim => claim.claim_id !== baselineClaim)!;
    expect(adopted).toMatchObject({ body: edited, form: "Insight", state: "Uncertainty", contributor: baseline.contributor, ai_proposed: true, evidence: [{ material_id: materialId, version: 1 }] });
    await expect(claimAiOrigin(owner, adopted.claim_id)).toContainText("Started as an AI draft");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit - 1}`);
    expect((await privateSession<Limited>(owner))!).toMatchObject({ remaining: limit - 1, questions_used: 1 });
    expect(alignments()).toBe(0);

    // The other members see a normal human claim with the origin line alone: no session, proposal or unadopted draft text, and still no draft.
    for (const page of others) {
      await expect(claimAiOrigins(page)).toHaveCount(1, { timeout: 30_000 });
      const seen = await workbenchValue(page, topic);
      expect(seen.value.claims.find(claim => claim.claim_id === adopted.claim_id)).toMatchObject({ body: edited, contributor: baseline.contributor, ai_proposed: true });
      for (const secret of [draft.proposal_id, session.session_id, draft.text!]) expect(seen.text).not.toContain(secret);
      await noLeaks(page, [draft.proposal_id, session.session_id, draft.text!]);
      await expect(claimDraftItems(page)).toHaveCount(0);
      expect(await privateSession<Limited>(page)).toBeNull();
    }
    for (const page of fixture.pages) await noUnderstanding(page);
    expect(world.watched()).toEqual([]);
  } finally {
    await fixture.close();
  }
});

test("an explicit automatic start spends one unit and stays private, the limit screens agree, the limit stops every question, and only an explicit new start continues after a resume", async ({ browser }) => {
  const world = await seedWorld(browser, "automatic", SLOW_STAGES);
  const { fixture, topic, ownerId } = world;
  try {
    const [owner, observer, consultant] = await openPages(world);
    const { unique, tag, directory } = fixture;
    const others = [observer, consultant];
    await openSession(owner);
    await openSession(observer);
    await openPrivatePanel(consultant);
    for (const page of others) await probeLive(page);
    const opened = (await privateSession<Automatic>(owner))!;
    const limit = opened.question_limit;
    expect(limit).toBeGreaterThanOrEqual(4);
    expect(opened).toMatchObject({ remaining: limit, questions_used: 0 });
    expect((await privateSession<Automatic>(observer))!.question_limit).toBe(limit);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${limit}`);
    await expectAutomatic(owner, topic, "before_start", limit);
    await expectAutomatic(observer, topic, "before_start", limit);
    await expect(automaticRunItems(owner)).toHaveCount(0);

    // One explicit start: its stages in order for the owner alone, one unit spent, one private question with its reason, recipient and scope.
    const startLog = await progressLog(owner, "automatic-questions", "optional");
    const started = await startAutomatic(owner);
    await expect.poll(async () => (await startLog()).includes(automaticStages[1])).toBe(true);
    for (const page of others) await noLeaks(page, [...automaticStages]);
    const first = await automaticSession(owner, started.response, 1, limit - 1);
    expect(await startLog()).toEqual([...automaticStages, ""]);
    expect(Object.keys(automaticRequestOf(started.payload)).sort()).toEqual(["command_id", "session_id"]);
    expect(first).toMatchObject({ remaining: limit - 1, questions_used: 1, question_limit: limit });
    expect(first.automatic_runs).toHaveLength(1);
    const firstRun = first.automatic_runs![0];
    expect(firstRun.status).toBe("waiting_for_answer");
    expect(firstRun.questions).toHaveLength(1);
    const [one] = firstRun.questions;
    expect(one.question).toMatch(questionText);
    expect(one.reason).toMatch(reasonText);
    expect(one.answer).toBeNull();
    const item = automaticQuestionItem(owner, one.question_id);
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await expect(automaticOpenMark(item, "unresolved")).toBeVisible();
    await expect(automaticField(item, "text")).toHaveText(one.question!);
    await expect(automaticField(item, "reason")).toHaveText(`Why this was asked: ${one.reason}`);
    await expect(automaticRunItem(owner, firstRun.run_id)).toContainText("Asked of: You");
    await expect(automaticRunItem(owner, firstRun.run_id)).toContainText("Visible to: Only me");
    await expect(automaticField(item, "answer")).toHaveCount(0);

    // A public fence proves the other members' pages judged the start: nothing of the run, the question, the stages or the session on them.
    await publicFence(directory, topic, `Fence material ${unique}`, others);
    const secrets = [one.question!, one.reason!, one.question_id, firstRun.run_id, first.session_id, ...automaticStages];
    for (const page of others) {
      expect(await kinds(page)).not.toContain("ai_session");
      await noLeaks(page, secrets);
      await expect(automaticQuestionItems(page)).toHaveCount(0);
    }
    await expect(automaticRunItems(observer)).toHaveCount(0);
    expect((await privateSession<Automatic>(observer))!.automatic_runs ?? []).toHaveLength(0);
    await expect(remaining(observer)).toHaveText(`Remaining questions: ${limit}`);

    // S-03 and S-12 show one limit: the value of the session itself, for the owner and for the member alike, and S-12 shows nobody's balance.
    await expectAutomatic(owner, topic, "in_progress", limit);
    await expectAutomatic(observer, topic, "before_start", limit);
    for (const page of [owner, observer]) {
      // S-03's path to S-12 (a client-side move), then the policy read itself on a freshly loaded S-12.
      await automaticSettingsLink(page).click();
      await expect(page).toHaveURL(new RegExp(`${routes.sharingSettings(topic)}#settings-automation-heading$`));
      await expectAutomationPanel(page, limit);
      const policy = await openAutomationPolicy(page, topic);
      expect(policy).toEqual({ question_limit: limit });
      await expectAutomationPanel(page, limit);
      await openEvidence(page, topic);
      await openPrivatePanel(page);
    }
    await probeLive(observer);
    await expectAutomatic(owner, topic, "in_progress", limit);
    await expectAutomatic(observer, topic, "before_start", limit);
    await expect(automaticRunItems(owner)).toHaveCount(1);
    await expect(item).toHaveAttribute("data-question-state", "unresolved");

    // Manual questions draw on the same balance down to zero: the page says it stopped, nothing is asked or started, the unanswered question is
    // untouched, and the session never goes past its limit.
    for (let left = limit - 1; left > 0; left -= 1) {
      const { session } = await ask<{ remaining: number }>(owner, `Spend one ${left} ${tag}`);
      expect(session.remaining).toBe(left - 1);
    }
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(sessionStatus(owner, "Question budget exhausted. Unresolved questions remain.")).toBeVisible();
    await expect(askButton(owner)).toBeDisabled();
    await expect(startAutomaticButton(owner)).toBeDisabled();
    await openPrivateTools(owner);
    await expect(checkOpener(owner)).toBeDisabled();
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await expect(automaticField(item, "answer")).toHaveCount(0);
    const spent = (await privateSession<Automatic>(owner))!;
    expect(spent).toMatchObject({ remaining: 0, questions_used: limit, question_limit: limit });
    expect(spent.automatic_runs).toEqual([firstRun]);
    // A start while the first run is still open and the balance is 0 is refused by the server as a typed refusal code (not a session or record
    // identifier) and spends nothing: the balance and the used count stay as they were and the limit is not passed.
    const refusal = await jobRefusal(owner, started.request, automaticAsNewCommand(started.payload));
    expect(refusal).toMatch(/^[A-Za-z]+$/);
    expect(refusal).not.toContain(first.session_id);
    const refused = (await privateSession<Automatic>(owner))!;
    expect(refused).toMatchObject({ remaining: 0, questions_used: limit, question_limit: limit });
    expect(refused.automatic_runs).toEqual([firstRun]);

    // A raised limit and a resume continue nothing: the same balance spent, no new question, the same open run and question.
    runCli(["admin", "session-limit", "--session", first.session_id, "--limit", String(limit + 2), "--actor-id", ownerId]);
    await expect(remaining(owner)).toHaveText("Remaining questions: 2", { timeout: 30_000 });
    await expect(sessionStatus(owner, "The session is paused. Resume to continue asking questions.")).toBeVisible();
    await expect(askButton(owner)).toBeDisabled();
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    await resumeAiSession(owner);
    await expect(askButton(owner)).toBeEnabled();
    await expect(remaining(owner)).toHaveText("Remaining questions: 2");
    // The open run still holds the start: nothing was started by the resume.
    await expect(startAutomaticButton(owner)).toBeDisabled();
    await expect(automaticQuestionItems(owner)).toHaveCount(1);
    await expect(automaticRunItems(owner)).toHaveCount(1);
    await expect(item).toHaveAttribute("data-question-state", "unresolved");
    const resting = (await privateSession<Automatic>(owner))!;
    expect(resting).toMatchObject({ remaining: 2, questions_used: limit, question_limit: limit + 2 });
    expect(resting.automatic_runs).toEqual([firstRun]);

    // The owner ends the open run herself and starts again explicitly: exactly one unit, a new run and a new question, and the earlier question
    // stays unanswered, as it was, with no next check recorded for it.
    await stopAutomatic(owner);
    await expect(automaticRunItem(owner, firstRun.run_id)).toHaveAttribute("data-run-status", "stopped");
    await expect(item).toHaveAttribute("data-question-state", "unanswered");
    await expect(automaticField(item, "answer")).toHaveCount(0);
    await expect(remaining(owner)).toHaveText("Remaining questions: 2");
    await expect(startAutomaticButton(owner)).toBeEnabled();
    const restartLog = await progressLog(owner, "automatic-questions", "optional");
    const restarted = await startAutomatic(owner);
    await expect.poll(async () => (await restartLog()).includes(automaticStages[1])).toBe(true);
    const second = await automaticSession(owner, restarted.response, 2, 1);
    expect(await restartLog()).toEqual([...automaticStages, ""]);
    expect(second.remaining).toBe(1);
    const after = (await privateSession<Automatic>(owner))!;
    expect(after).toMatchObject({ remaining: 1, questions_used: limit + 1, question_limit: limit + 2 });
    expect(second.automatic_runs).toHaveLength(2);
    const [stopped, current] = second.automatic_runs!;
    expect(stopped.run_id).toBe(firstRun.run_id);
    expect(stopped.status).toBe("stopped");
    // The question is kept as it was; it only stops being answerable once its run is stopped.
    const answerableOf = (question: object) => (question as { answerable?: boolean }).answerable;
    const unanswerable = (question: object) => { const { answerable, ...kept } = question as { answerable?: boolean }; return kept; };
    expect(firstRun.questions.map(answerableOf)).toEqual([true]);
    expect(stopped.questions.map(answerableOf)).toEqual([false]);
    expect(stopped.questions.map(unanswerable)).toEqual(firstRun.questions.map(unanswerable));
    expect(stopped.next_check).toBeUndefined();
    expect(current.run_id).not.toBe(firstRun.run_id);
    expect(current.status).toBe("waiting_for_answer");
    expect(current.continued).toBeUndefined();
    expect(current.questions).toHaveLength(1);
    const [next] = current.questions;
    expect(next.question_id).not.toBe(one.question_id);
    expect(next.question).toMatch(questionText);
    expect(next.answer).toBeNull();
    await expect(automaticQuestionItem(owner, next.question_id)).toHaveAttribute("data-question-state", "unresolved");
    await expect(item).toHaveAttribute("data-question-state", "unanswered");
    await expect(automaticField(item, "text")).toHaveText(one.question!);
    await expect(automaticField(item, "reason")).toHaveText(`Why this was asked: ${one.reason}`);
    await expect(automaticAnswerForm(item)).toHaveCount(0);
    await expect(automaticRunItem(owner, firstRun.run_id)).toContainText("Asked of: You");
    await expect(automaticRunItem(owner, firstRun.run_id)).toContainText("Visible to: Only me");
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    expect(after.remaining).toBeGreaterThanOrEqual(0);
    expect(after.questions_used).toBeLessThanOrEqual(after.question_limit);

    // The other members saw none of the later steps either, and no understanding, stance or decision came of any of it.
    await publicFence(directory, topic, `Later fence material ${unique}`, others);
    const later = [...secrets, next.question!, next.reason!, next.question_id, current.run_id];
    for (const page of others) {
      expect(await kinds(page)).not.toContain("ai_session");
      await noLeaks(page, later);
      await expect(automaticQuestionItems(page)).toHaveCount(0);
    }
    for (const page of fixture.pages) await noUnderstanding(page);
    expect(world.watched()).toEqual([]);
  } finally {
    await fixture.close();
  }
});
