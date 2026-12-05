import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  agreeOnWording, answeredSession, ask, decisionPanel, expectTopicVersionOf, goToArea, jobDirectly, jobRefusal, kinds, live, noLeaks, openSession,
  privatePanel, probe, readAgainReflected, refinementRegion, register, remaining, shownTopicVersion,
  draftProvenance, loseNextResponse, setupDecisionTopic, submitRefinement, suggestWording, uuids as uuid, wordingChange, wordingClarification, wordingSession, workbench,
} from "./support";
import type { WordingClarificationPayload } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const unknown = "The outcome of your suggestion request is unknown. Request again to confirm; the same request is reused.";
const onlyRelated = "Only related members can request an AI wording suggestion.";
const secrets = ["Synthetic clarified wording", "Synthetic clarified conditions", "Synthetic point"];
const item = (page: Page, n: number) => wordingClarification(page).locator(`#wording-clarification-${n}`);
const questions = async (page: Page) => Number((await remaining(page).innerText()).match(/\d+$/)![0]);
/** The S-08 read the panel applied after the header's `Read again`. */
const readAgreement = (page: Page) => readAgainReflected<Record<string, unknown>>(page, decisionPanel(page), "read_topic_agreement_reflected");
function withoutReadAt(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(withoutReadAt);
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).filter(([key]) => key !== "read_at_micros").map(([key, entry]) => [key, withoutReadAt(entry)]));
  return value;
}

async function setup(browser: Browser, label: string, approved = true, withPremise = true) {
  let material = "";
  let premise = "";
  let claim = "";
  const fixture = await setupDecisionTopic(browser, label, (directory, topic, unique) => {
    if (!withPremise) return;
    material = register(directory, topic, `Pilot log ${unique}`).target_id;
    claim = `Most decisions are written down ${unique}`;
    premise = workbench(directory, topic, "tracer_owner", { RecordClaim: {
      body: claim, form: "Claim", state: "Conditional assumption", evidence: [{ material_id: material, version: 1 }],
      condition: `Confirm with the decision log audit ${unique}`, scope: null, review_result: null,
    } }).target_id;
    workbench(directory, topic, "tracer_owner", { RecordClaim: {
      body: `The pilot may need a different owner ${unique}`, form: "Claim", state: "Uncertainty",
      evidence: [], condition: null, scope: null, review_result: null,
    } });
  }, { approved });
  try {
    const flow = await agreeOnWording(fixture, "Agree", {
      wording: `Adopt a written-decision pilot ${fixture.unique}`, uncertainty: `Team count is not final ${fixture.unique}`,
      premise: withPremise ? { state: "Conditional assumption", claim } : undefined,
    });
    await openSession(fixture.pages[0]);
    return { ...fixture, flow, material, premise };
  } catch (error) { await fixture.close(); throw error; }
}

test("private wording suggestions debit once despite a lost response and fill the human refinement editor without creating agreement", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "clarify-private");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique, flow } = fixture;
    const beforeWording = withoutReadAt(await readAgreement(owner));
    const before = await questions(owner);
    const turnCount = await privatePanel(owner).getByRole("article").count();
    const othersBefore = await Promise.all([observer, consultant].map(readAgreement));
    await probe(observer); await probe(consultant);
    await expect(wordingClarification(owner).getByText(`Questions left in your private session: ${before}`, { exact: true })).toBeVisible();

    // The server commits, but the browser never receives the response. Live session updates and Reload must not discard the command.
    let lost: Request | undefined;
    await owner.route("**/*suggest_wording_clarification*", async route => {
      lost = route.request();
      const response = await route.fetch();
      expect(response.ok(), await response.text()).toBe(true);
      await route.abort("failed");
    }, { times: 1 });
    await wordingClarification(owner).locator("#wording-clarification-request").click();
    await expect(owner.locator("#wording-clarification-error")).toHaveText(unknown);
    expect(lost).toBeDefined();
    await readAgreement(owner);
    await expect(owner.locator("#wording-clarification-error")).toHaveText(unknown);
    const [confirmation] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("suggest_wording_clarification")),
      owner.locator("#wording-clarification-recover").click(),
    ]);
    await wordingSession(owner, confirmation);
    const payload = confirmation.request().postDataJSON() as WordingClarificationPayload;
    expect(payload).toEqual(lost!.postDataJSON());
    expect(Object.keys(payload.request).sort()).toEqual(["command_id", "session_id", "topic_version", "wording_version"]);
    expect(payload.request).toMatchObject({ topic_version: flow.topicVersion, wording_version: 1 });
    // The confirmed session, read whole: the same command sent again directly replays it (no stage, so no second question).
    const replayed = await jobDirectly(owner, confirmation.request(), payload);
    expect(replayed.filter(frame => frame.frame === "Progress"), JSON.stringify(replayed)).toHaveLength(0);
    const body = answeredSession<{ session_id: string; wording_clarifications: Record<string, unknown>[] }>(replayed);
    expect(body.wording_clarifications).toHaveLength(1);
    const suggestion = body.wording_clarifications[0];
    expect(Object.keys(suggestion).sort()).toEqual(["change_points", "conditions", "number", "perspective_omissions", "premises_omitted", "premises_used", "topic_version", "uncertainty", "unchanged", "wording", "wording_version"]);
    expect(suggestion.premises_used).toBe(1);
    expect(suggestion.perspective_omissions).toEqual({
      condition: 0, objection: 0, uncertainty: 1, unresolved_dissent: 0,
    });
    // Omission disclosure is typed counts only: no target, source or record id.
    expect(Object.keys(suggestion.perspective_omissions as object).sort()).toEqual(["condition", "objection", "uncertainty", "unresolved_dissent"]);
    // User-authored fixture strings contain UUIDs; only structural identifiers must be absent from the suggestion.
    expect(JSON.stringify(suggestion).replaceAll(unique, "fixture").match(uuid)).toBeNull();
    expect(body.session_id).toBe(payload.request.session_id);
    const first = item(owner, 1);
    await expect(first).toHaveAttribute("data-clarification-status", "current");
    await expect(first.getByRole("heading", { name: `AI suggestion 1 for decision wording v1 at Topic v${flow.topicVersion}`, exact: true })).toBeVisible();
    await expect(first.getByText("AI generated (not agreement)", { exact: true })).toBeVisible();
    await expect(first.getByText(`Synthetic clarified wording: ${flow.wording}`, { exact: true })).toBeVisible();
    await expect(first.getByText(`Synthetic clarified conditions: ${flow.conditions}`, { exact: true })).toBeVisible();
    await expect(first.getByText(flow.uncertainty, { exact: true })).toBeVisible();
    await expect(first.getByText("Wording: Synthetic point: the clarified wording may narrow who the decision covers.", { exact: true })).toBeVisible();
    await expect(first.getByText("Conditions: Synthetic point: the clarified conditions may change when the decision applies.", { exact: true })).toBeVisible();
    await expect(first.getByText("Inputs used: decision wording v1, its conditions and uncertainty, and 1 premise(s).", { exact: true })).toBeVisible();
    // Origin, inputs and what was left out are drawn before any text to review.
    await expect(first.getByText("Given to the AI: only this decision wording, its conditions and uncertainty, and the premises linked to it.", { exact: true })).toBeVisible();
    await expect(first.getByText("Some perspectives are missing.", { exact: true })).toBeVisible();
    await expect(first.getByText("Perspective records you can see but the AI was not given: 1 uncertainty.", { exact: true })).toBeVisible();
    const provenance = await draftProvenance(first).boundingBox();
    const proposed = await first.getByText(`Synthetic clarified wording: ${flow.wording}`, { exact: true }).boundingBox();
    expect(provenance!.y).toBeLessThan(proposed!.y);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);
    await expect(wordingClarification(owner).getByText(`Questions left in your private session: ${before - 1}`, { exact: true })).toBeVisible();
    await expect(privatePanel(owner).getByRole("article")).toHaveCount(turnCount);
    await expect(decisionPanel(owner).getByText("Consensus — all 2 related members agree to wording v1.", { exact: true })).toBeVisible();
    await expect(wordingClarification(owner).locator("article")).toHaveCount(0);

    register(fixture.directory, topic, `Fence ${unique}`);
    for (const [index, page] of [observer, consultant].entries()) {
      // The new material is shown in the evidence and claims area; the wording suggestions are in the decision area.
      await goToArea(page, "evidence");
      await expect(page.getByRole("heading", { name: `Fence ${unique}`, exact: true })).toBeVisible(live);
      await goToArea(page, "decision");
      await expect(wordingClarification(page).getByRole("heading", { name: "AI wording suggestions (private)", exact: true })).toBeVisible();
      await expect(wordingClarification(page).getByText(index === 0 ? "Open your private session in Private AI facilitation to request a suggestion." : onlyRelated, { exact: true })).toBeVisible();
      await expect(wordingClarification(page).locator("#wording-clarifications > li")).toHaveCount(0);
      await noLeaks(page, secrets);
      expect(await kinds(page)).not.toContain("ai_session");
      expect(withoutReadAt(await readAgreement(page))).toEqual(withoutReadAt(othersBefore[index]));
    }

    // Protect an existing human edit, then explicitly replace it with the AI proposal.
    await first.getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    let editor = refinementRegion(owner);
    await expect(editor.locator("#wording-refinement-ai-source")).toHaveText("Filled from AI suggestion 1 — AI generated (not agreement). Edit it and enter your own reason; you will be the author of the new wording version.");
    await expect(editor.getByLabel("Refined wording", { exact: true })).toHaveValue(`Synthetic clarified wording: ${flow.wording}`);
    await expect(editor.getByLabel("Refined conditions (optional)", { exact: true })).toHaveValue(`Synthetic clarified conditions: ${flow.conditions}`);
    await expect(editor.getByLabel("Refined uncertainty (optional)", { exact: true })).toHaveValue(flow.uncertainty);
    await expect(editor.getByLabel("Reason for the new wording version", { exact: true })).toHaveValue("");
    await expect(editor.locator("#wording-refinement-state")).toHaveText("Changed from decision wording v1: wording, conditions. This cannot be officialized directly.");
    await editor.getByLabel("Refined wording", { exact: true }).fill(`Human unsaved edit ${unique}`);
    await first.getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    await expect(owner.getByRole("button", { name: "Replace with suggestion 1", exact: true })).toBeVisible();
    await expect(editor.getByLabel("Refined wording", { exact: true })).toHaveValue(`Human unsaved edit ${unique}`);
    await owner.getByRole("button", { name: "Keep my refinement", exact: true }).click();
    await expect(editor.getByLabel("Refined wording", { exact: true })).toHaveValue(`Human unsaved edit ${unique}`);
    await first.getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    await owner.getByRole("button", { name: "Replace with suggestion 1", exact: true }).click();
    editor = refinementRegion(owner);
    const editedReason = `Clearer scope ${unique}`;
    const editedWording = `Synthetic clarified wording: ${flow.wording} for the pilot quarter`;
    await editor.getByLabel("Refined wording", { exact: true }).fill(editedWording);
    await editor.getByLabel("Reason for the new wording version", { exact: true }).fill(editedReason);
    expect(withoutReadAt(await readAgreement(owner))).toEqual(beforeWording);
    const revision = await submitRefinement(owner);
    expect(revision.response.ok(), await revision.response.text()).toBe(true);
    expect(Object.keys(revision.payload.request.action.ReviseDecision).sort()).toEqual(["conditions", "premises", "reason", "topic_version", "uncertainty", "wording", "wording_version"]);
    expect(revision.payload.request.action.ReviseDecision.premises).toEqual([fixture.premise]);
    // The request carries exactly what the human edited: the suggestion's conditions and uncertainty, their own wording and reason.
    expect(revision.payload.request.action.ReviseDecision).toMatchObject({
      topic_version: flow.topicVersion, wording_version: 1, wording: editedWording,
      conditions: `Synthetic clarified conditions: ${flow.conditions}`, uncertainty: flow.uncertainty, reason: editedReason,
    });
    await expect(owner.locator("#wording-refinement-status")).toContainText("Submitted as decision wording v2.");
    const applied = (await readAgreement(owner)).decision as {
      wording_version: number; wording: string; conditions: string | null; uncertainty: string | null; revision_reason: string | null; recorded_by: string;
      premises: { claim_id: string }[]; earlier_versions: { wording_version: number; wording: string }[];
    };
    expect(applied).toMatchObject({
      wording_version: 2, wording: editedWording, conditions: `Synthetic clarified conditions: ${flow.conditions}`, uncertainty: flow.uncertainty,
      revision_reason: editedReason, recorded_by: "tracer_owner",
    });
    expect(applied.premises.map(premise => premise.claim_id)).toEqual([fixture.premise]);
    expect(applied.earlier_versions).toMatchObject([{ wording_version: 1, wording: flow.wording }]);
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${flow.topicVersion}`, exact: true })).toBeVisible(live);
      await expect(wordingChange(page).locator("#wording-review-status")).toContainText("Review needed: decision wording v2 replaces v1.");
      await expect(decisionPanel(page).getByText("Not consensus — of 2 related members: 2 not stated", { exact: true })).toBeVisible();
      await expect(decisionPanel(page).getByText(/^tracer_owner · .+ UTC$/).first()).toBeVisible();
    }
    await expect(first).toHaveAttribute("data-clarification-status", "stale");
    await expect(first.getByText("Stale: the decision wording is now v2. This suggestion was made for v1.", { exact: true })).toBeVisible();
    await expect(first.getByRole("button")).toHaveCount(0);
  } finally { await fixture.close(); }
});

test("changed cited evidence stales a suggestion, rejects an old input version for free, and the last question pauses both inputs", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "clarify-stale");
  try {
    const [owner] = fixture.pages;
    const first = await suggestWording(owner);
    await wordingSession(owner, first.response);
    const afterFirst = await questions(owner);
    // The human fills the refinement editor from the suggestion while it is current; the cited evidence then changes.
    const sentAgreements: Request[] = [];
    owner.on("request", request => { if (request.method() === "POST" && request.url().includes("submit_agreement")) sentAgreements.push(request); });
    await item(owner, 1).getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    const editedWording = `Synthetic clarified wording: ${fixture.flow.wording} before the evidence changed`;
    const editedReason = `Human reason before the change ${fixture.unique}`;
    await refinementRegion(owner).getByLabel("Refined wording", { exact: true }).fill(editedWording);
    await refinementRegion(owner).getByLabel("Reason for the new wording version", { exact: true }).fill(editedReason);
    workbench(fixture.directory, fixture.topic, "tracer_owner", { ReviseMaterial: { material_id: fixture.material, version: 1, filename: "pilot-log.md", body: `# Pilot log revised ${fixture.unique}`, reason: `Correct pilot log ${fixture.unique}` } });
    await expect.poll(() => shownTopicVersion(decisionPanel(owner)), live).not.toBe(fixture.flow.topicVersion);
    for (const page of fixture.pages.slice(1)) await expectTopicVersionOf(decisionPanel(page), decisionPanel(owner));
    const now = await shownTopicVersion(decisionPanel(owner));
    await expect(item(owner, 1)).toHaveAttribute("data-clarification-status", "stale");
    await expect(item(owner, 1).getByText(`Stale: the topic context is now Topic v${now}. This suggestion was made at Topic v${fixture.flow.topicVersion}.`, { exact: true })).toBeVisible();
    await expect(item(owner, 1).getByText("Stale: Evidence changed — regenerate before use", { exact: true })).toBeVisible(live);
    await expect(item(owner, 1).getByRole("button")).toHaveCount(0);
    // A filled editor refuses to submit once its suggestion is stale: nothing is sent and the human's input stays.
    const staleEditor = refinementRegion(owner);
    await expect(staleEditor.locator("#wording-refinement-error")).toContainText("This refinement was filled from a suggestion that is out of date", live);
    const staleSubmit = staleEditor.getByRole("button", { name: "Submit as new wording version", exact: true });
    await expect(staleSubmit).toHaveAttribute("aria-disabled", "true");
    const posts = sentAgreements.length;
    // `aria-disabled` reads as not enabled to Playwright's actionability check; the press itself is a real click on the focusable button.
    await staleSubmit.click({ force: true });
    await readAgreement(owner);
    expect(sentAgreements).toHaveLength(posts);
    await expect(staleEditor.getByLabel("Refined wording", { exact: true })).toHaveValue(editedWording);
    await expect(staleEditor.getByLabel("Reason for the new wording version", { exact: true })).toHaveValue(editedReason);
    expect((await readAgreement(owner)).decision).toMatchObject({ wording_version: 1 });
    // An old input version is refused as a conflict before any stage, for free.
    const rejected = await jobDirectly(owner, first.request, { request: { ...first.payload.request, command_id: randomUUID() } });
    expect(rejected).toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "Conflict" } }]);
    await readAgreement(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${afterFirst}`);
    for (let count = afterFirst; count > 1; count--) await ask(owner, `Clarification budget question ${count} ${fixture.unique}`);
    const last = await suggestWording(owner);
    await wordingSession(owner, last.response);
    expect(last.payload.request.topic_version).toBe(now);
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(wordingClarification(owner).getByText("Questions left in your private session: 0", { exact: true })).toBeVisible();
    await expect(wordingClarification(owner).locator("#wording-clarification-request")).toBeDisabled();
    await expect(wordingClarification(owner).getByText("Your private session has no questions left, so a suggestion cannot be requested.", { exact: true })).toBeVisible();
    await expect(privatePanel(owner).getByRole("button", { name: "Ask privately", exact: true })).toBeDisabled();
    await expect(item(owner, 2)).toHaveAttribute("data-clarification-status", "current");
    await expect(wordingClarification(owner).locator("#wording-clarifications > li")).toHaveCount(2);
  } finally { await fixture.close(); }
});

test("a withdrawn source leaves no suggestion text, change points or disclosure, and no use of it", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "clarify-revoked");
  try {
    const [owner] = fixture.pages;
    await owner.setViewportSize({ width: 320, height: 568 });
    const first = await suggestWording(owner);
    await wordingSession(owner, first.response);
    await expect(item(owner, 1)).toHaveAttribute("data-clarification-status", "current");
    await item(owner, 1).getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    await expect(refinementRegion(owner)).toBeFocused();
    await expect(refinementRegion(owner).getByLabel("Refined wording", { exact: true })).toHaveValue(/^Synthetic clarified wording:/);
    workbench(fixture.directory, fixture.topic, "tracer_owner", { WithdrawMaterial: { material_id: fixture.material, reason: `Pilot log withdrawn ${fixture.unique}` } });
    const revoked = item(owner, 1);
    await expect(revoked.getByText("The source of this suggestion is no longer available, so its text is not shown.", { exact: true })).toBeVisible(live);
    await expect(revoked).toHaveAttribute("data-clarification-status", "stale");
    await expect(revoked.getByRole("button")).toHaveCount(0);
    const editor = refinementRegion(owner);
    await expect(editor.getByText(/^This refinement was filled from a suggestion that is out of date/)).toBeVisible(live);
    await expect(editor.getByLabel("Refined wording", { exact: true })).toHaveCount(0);
    await expect(editor.getByRole("button", { name: "Submit as new wording version", exact: true })).toHaveCount(0);
    for (const gone of ["Suggested wording", "Points where meaning or conditions may change", "Inputs used", "AI generated (not agreement)", "Perspective records you can see"]) {
      await expect(revoked.getByText(gone)).toHaveCount(0);
    }
    for (const surface of [await owner.content(), await owner.locator("body").ariaSnapshot()]) {
      for (const secret of secrets) expect(surface).not.toContain(secret);
    }
    const reread = await jobDirectly(owner, first.request, first.payload);
    const body = answeredSession<{ wording_clarifications: Record<string, unknown>[] }>(reread);
    expect(body.wording_clarifications).toHaveLength(1);
    expect(body.wording_clarifications[0]).toMatchObject({ wording: "", conditions: null, uncertainty: null, change_points: [], premises_used: 0, premises_omitted: 0 });
    expect(body.wording_clarifications[0]).not.toHaveProperty("perspective_omissions");
  } finally { await fixture.close(); }
});

test("a committed refinement whose response is lost is confirmed by the same command after its source is withdrawn, not as a second revision", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "clarify-lost-refine");
  try {
    const [owner] = fixture.pages;
    const { unique, flow } = fixture;
    const first = await suggestWording(owner);
    await wordingSession(owner, first.response);
    await item(owner, 1).getByRole("button", { name: "Use suggestion 1 in the refinement editor", exact: true }).click();
    const editor = refinementRegion(owner);
    // The human's own accepted wording: it deliberately shares nothing with the model-generated text, which must vanish once its source is withdrawn.
    const edited = `Human-authored pilot wording confirmed after a lost response ${unique}`;
    const reason = `Confirm without a second revision ${unique}`;
    const conditions = `Human-authored conditions: apply only to the pilot teams ${unique}`;
    await editor.getByLabel("Refined wording", { exact: true }).fill(edited);
    await editor.getByLabel("Refined conditions (optional)", { exact: true }).fill(conditions);
    await editor.getByLabel("Reason for the new wording version", { exact: true }).fill(reason);
    const sent: Request[] = [];
    owner.on("request", request => { if (request.method() === "POST" && request.url().includes("submit_agreement")) sent.push(request); });

    // The server commits wording v2, but the browser never receives the response.
    const lostResponse = await loseNextResponse(owner, "submit_agreement");
    await editor.getByRole("button", { name: "Submit as new wording version", exact: true }).click();
    await expect(editor.locator("#wording-refinement-error")).toContainText("Outcome unknown:");
    const lost = lostResponse();
    expect(sent).toHaveLength(1);
    const original = JSON.parse(lost.body) as { request: { command_id: string; action: { ReviseDecision: { wording: string; conditions: string | null; reason: string; wording_version: number } } } };
    expect(original.request.action.ReviseDecision).toMatchObject({ wording: edited, conditions, reason, wording_version: 1 });
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${flow.topicVersion}`, exact: true })).toBeVisible(live);
    }

    // The source is then withdrawn: the suggestion text is gone, and the unknown command is still the only thing the editor can send.
    workbench(fixture.directory, fixture.topic, "tracer_owner", { WithdrawMaterial: { material_id: fixture.material, reason: `Pilot log withdrawn ${unique}` } });
    await expect(item(owner, 1).getByText("The source of this suggestion is no longer available, so its text is not shown.", { exact: true })).toBeVisible(live);
    await expect(item(owner, 1).getByRole("button")).toHaveCount(0);
    await expect(editor.locator("#wording-refinement-error")).toContainText("Outcome unknown:");
    await expect(editor.getByRole("button", { name: "Submit as new wording version", exact: true })).toHaveCount(0);
    const recover = editor.locator("#wording-refinement-recovery");
    await expect(recover).toBeVisible();
    expect(sent).toHaveLength(1);

    const confirming = owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_agreement"));
    await recover.click();
    const confirmation = await confirming;
    expect(confirmation.ok(), await confirmation.text()).toBe(true);
    expect(confirmation.request().postData()).toBe(lost.body);
    expect(sent).toHaveLength(2);
    expect(sent[1].postData()).toBe(lost.body);

    // The agreement holds one revision made by that command: v2 with the human's wording and reason, no v3.
    const applied = (await readAgreement(owner)).decision as {
      wording_version: number; wording: string; conditions: string | null; revision_reason: string | null; recorded_by: string; earlier_versions: { wording_version: number }[];
    };
    expect(applied).toMatchObject({ wording_version: 2, wording: edited, conditions, revision_reason: reason, recorded_by: "tracer_owner" });
    expect(applied.earlier_versions.map(version => version.wording_version)).toEqual([1]);
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${flow.topicVersion}`, exact: true })).toBeVisible(live);
    }
    await expect(owner.getByText(/Decision wording v3/)).toHaveCount(0);
    await expect(decisionPanel(owner).getByText(edited, { exact: true }).first()).toBeVisible();
    for (const surface of [await owner.content(), await owner.locator("body").ariaSnapshot()]) {
      for (const secret of secrets) expect(surface).not.toContain(secret);
    }
  } finally { await fixture.close(); }
});

test("processing approval, related membership and private-session ownership are enforced without spending a question", async ({ browser }) => {
  test.setTimeout(240_000);
  const denied = await setup(browser, "clarify-denied", false, false);
  try {
    const [owner] = denied.pages;
    const before = await questions(owner);
    const failed = await suggestWording(owner);
    // A refusal is the stream's outcome (a 200); the region says it, and the same request sent again directly reads its code.
    expect(failed.response.ok()).toBe(true);
    await expect(owner.locator("#wording-clarification-error")).toHaveText("The suggestion was not made: AI processing is not approved for this topic. No question was used.");
    expect(await jobRefusal(owner, failed.request, failed.payload)).toBe("Denied");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before}`);
    await expect(wordingClarification(owner).locator("#wording-clarifications > li")).toHaveCount(0);
  } finally { await denied.close(); }
  const fixture = await setup(browser, "clarify-access");
  try {
    const [owner, , consultant] = fixture.pages;
    const success = await suggestWording(owner);
    await wordingSession(owner, success.response);
    const ownerRemaining = await questions(owner);
    const opening = consultant.waitForResponse(response => response.url().includes("open_topic_ai_session") && response.ok());
    await openSession(consultant);
    const loaded = await (await opening).json() as { session_id: string };
    const consultantRemaining = await questions(consultant);
    await expect(wordingClarification(consultant).getByText(onlyRelated, { exact: true })).toBeVisible();
    await expect(wordingClarification(consultant).locator("#wording-clarification-request")).toHaveCount(0);
    const own = await jobDirectly(consultant, success.request, { request: { ...success.payload.request, session_id: loaded.session_id, command_id: randomUUID() } });
    expect(own).toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "NotRelated" } }]);
    const foreign = await jobDirectly(consultant, success.request, { request: { ...success.payload.request, command_id: randomUUID() } });
    const absent = await jobDirectly(consultant, success.request, { request: { ...success.payload.request, session_id: randomUUID(), command_id: randomUUID() } });
    expect(foreign).toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "NotFound" } }]);
    expect(foreign).toEqual(absent);
    await expect(remaining(consultant)).toHaveText(`Remaining questions: ${consultantRemaining}`);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${ownerRemaining}`);
  } finally { await fixture.close(); }
});
