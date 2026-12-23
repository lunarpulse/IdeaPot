import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import type { OfficializePayload } from "./support";
import {
  agreeOnWording, commandId, conflict, decisionPanel, expectTopicVersion, expectTopicVersionOf, live, officialContent, officialize, openDisclosure, openOfficialView, openPreview,
  openRefinement, previewOpener, previewRegion, readAgainReflected, refinementRegion, register, reloadReflected, replay, setupDecisionTopic, stateDecision, submitRefinement, wordingChange,
  expectExperienceFloor, workbench, refusalCode,
} from "./support";

const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type OfficialRecord = { official_version: number; wording_version: number; topic_version: number; wording: string; conditions: string | null; uncertainty: string | null };
type OfficialContentRead = { topic_version: number; current_wording_version: number | null; current: OfficialRecord | null; past: OfficialRecord[] };
type WordingRead = { wording_version: number; topic_version: number; wording: string; conditions: string | null; uncertainty: string | null };
type AgreementRead = {
  topic_version: number;
  decision: (WordingRead & { earlier_versions: WordingRead[] }) | null;
  related_members: { handle: string; statement?: unknown }[];
};

// Exact S-08 strings (crates/web/src/wording_refinement.rs, crates/web/src/agreement.rs, crates/web/src/official.rs).
const refineHelp = "Refining starts from this wording. Any change to the wording, conditions or uncertainty, even a typo fix, becomes a new wording version that every related member states on again; it cannot be officialized directly.";
const blocked = "Your refinement changes the agreed wording, conditions or uncertainty, so this preview cannot be officialized. Submit the refinement as a new wording version, or discard it to officialize the preview as it is.";
const base = (wording: number, topic: number) => `Refining decision wording v${wording} at Topic v${topic}. Any difference from it, even a typo fix, is a change of meaning or conditions: it is submitted as a new wording version, every related member must state on it again, and it cannot be officialized directly.`;
const unchanged = (wording: number) => `No changes from decision wording v${wording}. The preview can be officialized as it is.`;
const changed = (wording: number, fields: string) => `Changed from decision wording v${wording}: ${fields}. This cannot be officialized directly.`;
const nothingToSubmit = (wording: number) => `Nothing to submit: the refinement matches decision wording v${wording}. Officialize the preview as it is, or change the wording, conditions or uncertainty.`;
const reasonMissing = "Reason for revision is required";
const conflictShown = "Not submitted: the topic or the decision wording changed after your preview. Your refinement is kept. Reload the decision to compare it with the current wording, then submit again.";
const unknownShown = "Outcome unknown: the new wording version may or may not have been recorded. Your refinement is kept; submit again to confirm (the same request is reused).";
const submitted = (wording: number) => `Submitted as decision wording v${wording}. It is not official: every related member must state on it again before it can be officialized.`;
const reviewNeeded = (current: number, previous: number) => `Review needed: decision wording v${current} replaces v${previous}. Statements on earlier wording do not count; every related member must state on v${current}.`;
const allStated = (current: number) => `Every related member has stated on decision wording v${current}.`;
const onlyRelated = "Only related members can officialize this decision.";
const alreadyOfficial = (official: number, topic: number) => `This wording is already official as official version ${official} at Topic v${topic}.`;
const officializedAs = (official: number) => `Officialized as official version ${official}. Read it in the Official view of the topic workbench.`;
const consensusOn = (wording: number) => `Consensus — all 2 related members agree to wording v${wording}.`;
const reviseKeys = ["conditions", "reason", "topic_version", "uncertainty", "wording", "wording_version"];
const officializeKeys = ["command_id", "topic_id", "topic_version", "wording_version"];

const label = (region: Locator, name: string) => region.getByLabel(name, { exact: true });
/** The S-08 read the panel applied after the header's `Read again`. */
const readAgreement = (page: Page) => readAgainReflected<AgreementRead>(page, decisionPanel(page), "read_topic_agreement_reflected");
const readOfficial = (page: Page) => reloadReflected<OfficialContentRead>(page, officialContent(page), "Reload official content", "read_official_content_reflected");

/** Every `submit_agreement` request `page` sends from now on. */
function agreementSubmissions(page: Page): Request[] {
  const sent: Request[] = [];
  page.on("request", request => { if (request.method() === "POST" && request.url().includes("submit_agreement")) sent.push(request); });
  return sent;
}

/** The before/after lines of the one changed field `field` in `list` (the editor's or the S-08 change list). */
async function expectOnlyChange(list: Locator, field: string, lines: string[]) {
  await expect(list.locator(":scope > li")).toHaveCount(1);
  const item = list.locator(`:scope > li[data-field="${field}"]`);
  await expect(item).toHaveCount(1);
  await expect(item.locator("p")).toHaveText(lines);
  await expect(item.locator('p[data-side="before"]')).toHaveText(lines[1]);
  await expect(item.locator('p[data-side="after"]')).toHaveText(lines[2]);
}

test("a one-letter refinement in the preview becomes a new wording version that both related members state on again before it is officialized", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "refine-typo", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const t = flow.topicVersion;
    const sent = agreementSubmissions(observer);

    // The preview offers refining, described as always producing a new wording version.
    const preview = await openPreview(observer);
    await expect(preview.locator("#refine-wording-help")).toHaveText(refineHelp);
    await expect(preview.getByRole("button", { name: "Refine wording", exact: true })).toHaveAccessibleDescription(refineHelp);
    // The opener of the editor, beside the preview it belongs to, meets the floor before it opens.
    await expectExperienceFloor(preview, { present: [preview.getByRole("button", { name: "Refine wording", exact: true })] });
    const editor = await openRefinement(observer);
    await expect(editor.getByRole("heading", { name: "Refine official wording", exact: true })).toBeVisible();
    await expect(label(editor, "Refined wording")).toHaveValue(flow.wording);
    await expect(label(editor, "Refined conditions (optional)")).toHaveValue(flow.conditions);
    await expect(label(editor, "Refined uncertainty (optional)")).toHaveValue(flow.uncertainty);
    await expect(label(editor, "Reason for the new wording version")).toHaveValue("");
    await expect(editor.locator("#wording-refinement-base")).toHaveText(base(1, t));
    await expect(editor.locator("#wording-refinement-state")).toHaveText(unchanged(1));
    await expect(editor.locator("#wording-refinement-changes")).toHaveCount(0);
    await expect(preview.getByRole("button", { name: "Officialize decision", exact: true })).toBeVisible();
    await expect(preview.locator("#officialize-blocked")).toHaveCount(0);

    // One changed letter is a change of meaning: the preview can no longer be officialized.
    const refined = `Officialise a bounded pilot ${unique}`;
    await label(editor, "Refined wording").fill(refined);
    await expect(editor.locator("#wording-refinement-state")).toHaveText(changed(1, "wording"));
    await expectOnlyChange(editor.locator("#wording-refinement-changes"), "wording", ["Wording changed", `Before (v1): ${flow.wording}`, `After (refined): ${refined}`]);
    await expect(preview.locator("#officialize-blocked")).toHaveText(blocked);
    await expect(observer.getByRole("button", { name: "Officialize decision", exact: true })).toHaveCount(0);

    // A missing reason is refused in the browser without a request: the count of problems, the field's problem and the focus on it.
    await editor.getByRole("button", { name: "Submit as new wording version", exact: true }).click();
    const reason = label(editor, "Reason for the new wording version");
    await expect(reason).toHaveAttribute("aria-invalid", "true");
    await expect(reason).toHaveAccessibleDescription(reasonMissing);
    await expect(reason).toBeFocused();
    await expect(label(editor, "Refined wording")).not.toHaveAttribute("aria-invalid");
    const error = editor.locator("#wording-refinement-error");
    await expect(error).toHaveText("Not submitted: 1 field needs attention.");
    await expect(error).toHaveAttribute("role", "alert");
    expect(sent).toHaveLength(0);
    // The open editor in its error state (inputs, actions and the problem line) meets the experience floor.
    await expectExperienceFloor(editor, {
      present: [label(editor, "Refined wording"), label(editor, "Refined conditions (optional)"), label(editor, "Refined uncertainty (optional)"), reason, error, editor.getByRole("button", { name: "Submit as new wording version", exact: true })],
    });

    // Submitting records a revision of v1 with the refined wording and the unchanged context.
    const why = `Fix the spelling ${unique}`;
    await reason.fill(why);
    const revision = await submitRefinement(observer);
    expect(revision.response.ok(), await revision.response.text()).toBe(true);
    expect(sent).toHaveLength(1);
    const action = revision.payload.request.action.ReviseDecision;
    expect(Object.keys(action).sort()).toEqual(reviseKeys);
    expect(action).toEqual({ topic_version: t, wording_version: 1, wording: refined, conditions: flow.conditions, uncertainty: flow.uncertainty, reason: why });
    expect(revision.payload.request).toMatchObject({ command_id: commandId, topic_id: topic });
    const status = observer.locator("#wording-refinement-status");
    await expect(status).toHaveText(submitted(2));
    await expect(status).toHaveAttribute("role", "status");
    // Once the read holds the new wording version, the focus lands on it.
    await expect(decisionPanel(observer).locator("#decision-wording")).toHaveText(`Decision wording v2 · Topic v${t}`);
    await expect(decisionPanel(observer).locator("#decision-wording")).toBeFocused();
    await expect(refinementRegion(observer)).toHaveCount(0);
    await expect(previewRegion(observer)).toHaveCount(0);
    await expect(decisionPanel(observer).getByRole("alert")).toHaveCount(0);

    // Every member sees v2, what changed from v1 and who still has to state on it, without reloading.
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${t}`, exact: true })).toBeVisible(live);
      const change = wordingChange(page);
      await expect(change.getByRole("heading", { name: "Changes from decision wording v1", exact: true })).toBeVisible();
      await expect(change.locator("#wording-review-status")).toHaveText(reviewNeeded(2, 1));
      await expect(change.getByText("Not yet stated on v2:", { exact: true })).toBeVisible();
      await expectOnlyChange(change.locator("#wording-changes"), "wording", ["Wording changed", `Before (v1): ${flow.wording}`, `After (v2): ${refined}`]);
      await expect(change.locator("#wording-change-none")).toHaveCount(0);
      await expect(decisionPanel(page).getByText("Not consensus — of 2 related members: 2 not stated", { exact: true })).toBeVisible();
      await expect(previewOpener(page)).toHaveAttribute("aria-disabled", "true");
      await expect(change.locator("article")).toHaveCount(0);
    }
    await expect(refinementRegion(consultant)).toHaveCount(0);
    const read = await readAgreement(consultant);
    expect(read.decision).toMatchObject({ wording_version: 2, topic_version: t, wording: refined, conditions: flow.conditions, uncertainty: flow.uncertainty });
    expect(read.decision!.earlier_versions[0]).toMatchObject({ wording_version: 1, topic_version: t, wording: flow.wording, conditions: flow.conditions, uncertainty: flow.uncertainty });
    expect(read.related_members.every(member => !member.statement)).toBe(true);
    const pending = read.related_members.map(member => member.handle);
    expect([...pending].sort()).toEqual(["tracer_observer", "tracer_owner"]);
    for (const page of fixture.pages) await expect(wordingChange(page).locator("#wording-review-pending > li")).toHaveText(pending);

    // The earlier wording and its statements stay as history.
    for (const page of fixture.pages) {
      const earlier = await openDisclosure(decisionPanel(page), "Earlier wording versions");
      await expect(earlier.getByRole("heading", { name: `Decision wording v1 · Topic v${t}`, exact: true })).toBeVisible();
      await expect(earlier.getByText(flow.wording, { exact: true })).toBeVisible();
      const history = await openDisclosure(decisionPanel(page), "Statement history");
      await expect(history.getByText("tracer_owner: Agree (v1)", { exact: true })).toBeVisible();
      await expect(history.getByText("tracer_observer: Agree (v1)", { exact: true })).toBeVisible();
    }

    // Nothing is official yet.
    const empty = await openOfficialView<OfficialContentRead>(consultant);
    expect(empty.value).toMatchObject({ current_wording_version: 2, current: null, past: [] });

    // Both related members state on v2; the review then resolves and v2 is officialized as it was agreed.
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees to the refined pilot ${unique}`);
    for (const page of fixture.pages) await expect(wordingChange(page).locator("#wording-review-pending > li")).toHaveText(["tracer_observer"]);
    await stateDecision(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) {
      await expect(wordingChange(page).locator("#wording-review-status")).toHaveText(allStated(2));
      await expect(wordingChange(page).locator("#wording-review-pending")).toHaveCount(0);
      await expect(decisionPanel(page).getByText(consensusOn(2), { exact: true })).toBeVisible();
    }
    await openPreview(observer);
    const official = await officialize(observer);
    expect(official.response.ok(), await official.response.text()).toBe(true);
    expect(Object.keys(official.payload.request).sort()).toEqual(officializeKeys);
    expect(official.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t, wording_version: 2 });
    expect((await official.response.json()).official_version).toBe(1);
    await expect(observer.locator("#officialization-status")).toHaveText(officializedAs(1));
    await expect(status).toHaveCount(0);
    const view = officialContent(consultant);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)", live);
    await expect(view.getByText(`Decision wording v2 · Topic v${t}`, { exact: true })).toBeVisible();
    await expect(view.getByText(refined, { exact: true })).toBeVisible();
    const settled = await readOfficial(consultant);
    expect(settled.current).toMatchObject({ official_version: 1, wording_version: 2, topic_version: t, wording: refined, conditions: flow.conditions, uncertainty: flow.uncertainty });
  } finally { await fixture.close(); }
});

test("refining official wording keeps official version 1 until the changed conditions are agreed and officialized, and refuses wording in an officialize request", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setupDecisionTopic(browser, "refine-official", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const t = flow.topicVersion;

    const initialPreview = await openPreview(observer);
    const unchangedEditor = await openRefinement(observer);
    await expect(unchangedEditor.locator("#wording-refinement-state")).toHaveText(unchanged(1));
    let firstRequest: Request | undefined;
    await observer.route("**/*officialize_decision*", async route => {
      firstRequest = route.request();
      const response = await route.fetch();
      expect(response.ok(), await response.text()).toBe(true);
      await route.abort("failed");
    }, { times: 1 });
    await initialPreview.getByRole("button", { name: "Officialize decision", exact: true }).click();
    await expect(observer.locator("#officialization-error")).toHaveText("Outcome unknown: officialization may or may not have been recorded. Officialize again to confirm; the same request is reused.");
    await unchangedEditor.getByRole("button", { name: "Discard refinement", exact: true }).click();
    await expect(refinementRegion(observer)).toHaveCount(0);
    await expect(previewOpener(observer)).toBeFocused();
    await expect(observer.locator("#refine-wording")).toHaveCount(0);
    expect(firstRequest).toBeDefined();
    const first = { request: firstRequest!, payload: firstRequest!.postDataJSON() as OfficializePayload };
    const [confirmation] = await Promise.all([
      observer.waitForResponse(response => response.url().includes("officialize_decision") && response.request().method() === "POST"),
      observer.getByRole("button", { name: "Officialize again to confirm", exact: true }).click(),
    ]);
    expect(confirmation.ok(), await confirmation.text()).toBe(true);
    expect((await confirmation.json()).official_version).toBe(1);
    await expect(observer.locator("#officialization-status")).toHaveText(officializedAs(1));
    await openOfficialView(consultant);
    const view = officialContent(consultant);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(view.locator("#official-wording-fact")).toHaveCount(0);

    // An already official wording can still be refined; a changed condition replaces the already-official line.
    const preview = await openPreview(owner);
    await expect(preview.getByText(alreadyOfficial(1, t), { exact: true })).toBeVisible();
    const editor = await openRefinement(owner);
    await expect(editor.locator("#wording-refinement-state")).toHaveText(unchanged(1));
    const conditions = `${flow.conditions} Weekly check ${unique}`;
    await label(editor, "Refined conditions (optional)").fill(conditions);
    await expect(editor.locator("#wording-refinement-state")).toHaveText(changed(1, "conditions"));
    await expectOnlyChange(editor.locator("#wording-refinement-changes"), "conditions", ["Conditions changed", `Before (v1): ${flow.conditions}`, `After (refined): ${conditions}`]);
    await expect(preview.locator("#officialize-blocked")).toHaveText(blocked);
    await expect(preview.getByText(alreadyOfficial(1, t), { exact: true })).toHaveCount(0);
    await label(editor, "Reason for the new wording version").fill(`Check the pilot weekly ${unique}`);
    const revision = await submitRefinement(owner);
    expect(revision.response.ok(), await revision.response.text()).toBe(true);
    expect(revision.payload.request.action.ReviseDecision).toEqual({
      topic_version: t, wording_version: 1, wording: flow.wording, conditions, uncertainty: flow.uncertainty, reason: `Check the pilot weekly ${unique}`,
    });
    await expect(owner.locator("#wording-refinement-status")).toHaveText(submitted(2));

    // Official version 1 stays current and says that v2 is under discussion, live.
    await expect(view.locator("#official-wording-fact")).toHaveText("Decision wording v2 is being discussed in the Decision area. The official content is still decision wording v1.", live);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(view.getByText(flow.conditions, { exact: true })).toBeVisible();
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${t}`, exact: true })).toBeVisible(live);
      await expectOnlyChange(wordingChange(page).locator("#wording-changes"), "conditions", ["Conditions changed", `Before (v1): ${flow.conditions}`, `After (v2): ${conditions}`]);
      await expect(wordingChange(page).locator("#wording-review-status")).toHaveText(reviewNeeded(2, 1));
    }
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees to weekly checks ${unique}`);
    await expect(wordingChange(observer).locator("#wording-review-pending > li")).toHaveText(["tracer_observer"]);
    await stateDecision(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(2), { exact: true })).toBeVisible();

    // An officialize request that carries wording is refused and records nothing.
    const injected = `Injected official text ${unique}`;
    const refused = await replay(observer, first.request, { request: { ...first.payload.request, command_id: randomUUID(), topic_version: t, wording_version: 2, wording: injected } });
    expect(refused.ok).toBe(false);
    const unchangedRead = await readOfficial(consultant);
    expect(unchangedRead.current).toMatchObject({ official_version: 1, wording_version: 1, conditions: flow.conditions });

    // The agreed v2 is officialized as stored, and version 1 stays readable as a past official version.
    await openPreview(observer);
    const second = await officialize(observer);
    expect(second.response.ok(), await second.response.text()).toBe(true);
    expect(second.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t, wording_version: 2 });
    expect((await second.response.json()).official_version).toBe(2);
    const reads = [await openOfficialView<OfficialContentRead>(owner), await openOfficialView<OfficialContentRead>(observer)];
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 2 (current)", live);
    const settled = await readOfficial(consultant);
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-current-heading")).toHaveText("Official version 2 (current)");
      await expect(official.getByText(conditions, { exact: true })).toBeVisible();
      await expect(official.locator("#official-wording-fact")).toHaveCount(0);
      const past = official.locator("#official-past-versions > li#official-version-1");
      await expect(past).toHaveCount(1);
      await expect(past.getByText(`Conditions: ${flow.conditions}`, { exact: true })).toBeVisible();
    }
    for (const read of reads) {
      expect(read.text).not.toContain(injected);
      expect(read.value.current).toMatchObject({ official_version: 2, wording_version: 2, wording: flow.wording, conditions });
      expect(read.value.past).toEqual([expect.objectContaining({ official_version: 1, wording_version: 1, wording: flow.wording, conditions: flow.conditions, uncertainty: flow.uncertainty })]);
    }
    expect(JSON.stringify(settled)).not.toContain(injected);
    expect(settled.current).toMatchObject({ official_version: 2, wording_version: 2, conditions });
  } finally { await fixture.close(); }
});

test("a refinement keeps its draft through discard rules, a topic change, a conflict and a lost response, and its exact retained request is confirmed once", async ({ browser }) => {
  test.setTimeout(240_000);
  let fence = "";
  const fixture = await setupDecisionTopic(browser, "refine-conflict", (directory, topic, unique) => { fence = register(directory, topic, `Fence ${unique}`).target_id; });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const t = flow.topicVersion;
    const sent = agreementSubmissions(owner);

    // A member who is not related previews without a way to refine.
    const consultantPreview = await openPreview(consultant);
    await expect(consultantPreview.getByText(onlyRelated, { exact: true })).toBeVisible();
    await expect(consultant.getByRole("button", { name: "Refine wording", exact: true })).toHaveCount(0);
    await consultantPreview.getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(previewRegion(consultant)).toHaveCount(0);

    // A trailing space is a change; discarding restores the preview's officialization.
    const preview = await openPreview(owner);
    let editor = await openRefinement(owner);
    await label(editor, "Refined wording").fill(`${flow.wording} `);
    await expect(editor.locator("#wording-refinement-state")).toHaveText(changed(1, "wording"));
    await expect(preview.locator("#officialize-blocked")).toHaveText(blocked);
    await editor.getByRole("button", { name: "Discard refinement", exact: true }).click();
    await expect(refinementRegion(owner)).toHaveCount(0);
    const refine = preview.getByRole("button", { name: "Refine wording", exact: true });
    await expect(refine).toBeFocused();
    await expect(preview.getByRole("button", { name: "Officialize decision", exact: true })).toBeVisible();
    await expect(preview.locator("#officialize-blocked")).toHaveCount(0);

    // A reopened editor starts from the current wording again, and an unchanged refinement is never sent.
    editor = await openRefinement(owner);
    await expect(label(editor, "Refined wording")).toHaveValue(flow.wording);
    await expect(label(editor, "Reason for the new wording version")).toHaveValue("");
    await editor.getByRole("button", { name: "Submit as new wording version", exact: true }).click();
    const error = editor.locator("#wording-refinement-error");
    await expect(error).toHaveText(nothingToSubmit(1));
    await expect(error).toHaveAttribute("role", "alert");
    await expect(label(editor, "Refined wording")).toBeFocused();
    expect(sent).toHaveLength(0);

    // The topic changes while the owner edits: the preview is invalidated, the draft is kept.
    const refined = `Officialize a bounded two-team pilot ${unique}`;
    const why = `Two teams only ${unique}`;
    await label(editor, "Refined wording").fill(refined);
    await label(editor, "Reason for the new wording version").fill(why);
    workbench(directory, topic, "tracer_owner", { ReviseMaterial: { material_id: fence, version: 1, filename: "fence.md", body: `# Fence revised ${unique}`, reason: `The fence changed the topic ${unique}` } });
    const now = t + 1;
    await expectTopicVersion(decisionPanel(owner), now, live);
    for (const page of [observer, consultant]) await expectTopicVersionOf(decisionPanel(page), decisionPanel(owner));
    const invalidation = decisionPanel(owner).getByRole("alert").filter({ hasText: "This preview is no longer valid:" });
    await expect(invalidation).toHaveText(new RegExp(`^This preview is no longer valid: the topic context changed to Topic v${now}\\.`));
    const expectDraft = async () => {
      await expect(refinementRegion(owner)).toBeVisible();
      await expect(label(editor, "Refined wording")).toHaveValue(refined);
      await expect(label(editor, "Refined conditions (optional)")).toHaveValue(flow.conditions);
      await expect(label(editor, "Refined uncertainty (optional)")).toHaveValue(flow.uncertainty);
      await expect(label(editor, "Reason for the new wording version")).toHaveValue(why);
    };
    await expectDraft();

    // The revision pinned to the previewed topic version conflicts and keeps the draft.
    const stale = await submitRefinement(owner);
    expect(stale.response.ok()).toBe(false);
    expect(refusalCode(await stale.response.text())).toEqual("ContextChanged");
    expect(stale.payload.request.action.ReviseDecision).toMatchObject({ topic_version: t, wording_version: 1, wording: refined, reason: why });
    await expect(error).toHaveText(conflictShown);
    await expectDraft();
    for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v1 · Topic v${t}`, exact: true })).toBeVisible();

    // Reloading the decision rebases the conflicted draft on the current topic version.
    await readAgreement(owner);
    await expect(editor.locator("#wording-refinement-base")).toHaveText(base(1, now));
    await expect(error).toHaveCount(0);
    await expectDraft();

    // The rebased revision commits but its response is lost.
    let lost: { body: string; ok: boolean; text: string } | undefined;
    const { promise: responseReleased, resolve: releaseLostResponse } = Promise.withResolvers<void>();
    await owner.route("**/*submit_agreement*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData()!, ok: response.ok(), text: await response.text() };
      await responseReleased;
      await route.abort("failed");
    }, { times: 1 });
    await editor.getByRole("button", { name: "Submit as new wording version", exact: true }).click();
    for (const field of [label(editor, "Refined wording"), label(editor, "Refined conditions (optional)"), label(editor, "Refined uncertainty (optional)"), label(editor, "Reason for the new wording version")]) await expect(field).toBeDisabled();
    await expect(editor.getByRole("button", { name: "Submitting…", exact: true })).toBeDisabled();
    await expectDraft();
    releaseLostResponse();
    await expect(error).toHaveText(unknownShown);
    await expect(error).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostRequest = JSON.parse(lost!.body).request as typeof stale.payload.request;
    expect(lostRequest).toMatchObject({ command_id: commandId, topic_id: topic });
    expect(lostRequest.command_id).not.toBe(stale.payload.request.command_id);
    expect(lostRequest.action.ReviseDecision).toEqual({ topic_version: now, wording_version: 1, wording: refined, conditions: flow.conditions, uncertainty: flow.uncertainty, reason: why });
    for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${now}`, exact: true })).toBeVisible(live);

    // A reload keeps the retained request, its outcome-unknown line and the draft; only the recovery confirms it.
    const committed = await readAgreement(owner);
    expect(committed.decision).toMatchObject({ wording_version: 2, topic_version: now, wording: refined });
    expect(committed.decision!.earlier_versions).toHaveLength(1);
    await expect(error).toHaveText(unknownShown);
    await expect(editor.locator("#wording-refinement-base")).toHaveText(base(1, now));
    await expectDraft();
    await expect(editor.getByRole("button", { name: "Discard refinement", exact: true })).toBeDisabled();
    for (const field of [label(editor, "Refined wording"), label(editor, "Refined conditions (optional)"), label(editor, "Refined uncertainty (optional)"), label(editor, "Reason for the new wording version")]) await expect(field).toBeDisabled();
    await expect(editor.getByRole("button", { name: "Submit as new wording version", exact: true })).toBeDisabled();
    const recovery = editor.getByRole("button", { name: "Recover wording refinement", exact: true });
    await expect(recovery).toHaveAttribute("id", "wording-refinement-recovery");
    await expect(recovery).toBeEnabled();
    const [receipt] = await Promise.all([
      owner.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_agreement")),
      recovery.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    expect(receipt.request().postData()).toBe(lost!.body);
    expect(await receipt.json()).toEqual(JSON.parse(lost!.text));
    const status = owner.locator("#wording-refinement-status");
    await expect(status).toHaveText(submitted(2));
    await expect(decisionPanel(owner).locator("#decision-wording")).toHaveText(`Decision wording v2 · Topic v${now}`);
    await expect(decisionPanel(owner).locator("#decision-wording")).toBeFocused();
    await expect(refinementRegion(owner)).toHaveCount(0);
    await expect(recovery).toHaveCount(0);

    // Exactly one new wording version was recorded, and every member sees its change and pending review.
    const confirmed = await readAgreement(consultant);
    expect(confirmed.decision).toMatchObject({ wording_version: 2, topic_version: now, wording: refined });
    expect(confirmed.decision!.earlier_versions.map(version => version.wording_version)).toEqual([1]);
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${now}`, exact: true })).toBeVisible();
      await expectOnlyChange(wordingChange(page).locator("#wording-changes"), "wording", ["Wording changed", `Before (v1): ${flow.wording}`, `After (v2): ${refined}`]);
      await expect(wordingChange(page).locator("#wording-review-status")).toHaveText(reviewNeeded(2, 1));
    }
  } finally { await fixture.close(); }
});
