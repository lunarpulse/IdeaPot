import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import {
  expectExperienceFloor, noSurfaceCodes, agreeOnWording, checkUnderstanding, commandId, conflict, decisionPanel, events, expectTopicVersion, expectTopicVersionOf, form, goToArea, kinds, noLeaks, notificationKeys, officialContent,
  officialize, openOfficialView, openPreview, openUnderstanding, previewOpener, previewRegion, probe, recordAnchor, register, reloadReflected, replay, routes, setupDecisionTopic as setup,
  stateDecision as state, submitTo, understanding, uuid, workbench, officializeDescription as notVerification, refusalCode,
} from "./support";
import type { OfficializePayload } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type OfficialRecord = {
  official_version: number; wording_version: number; topic_version: number; wording: string; conditions: string | null; uncertainty: string | null;
  agreed_by: string[]; officialized_by: string; officialized_at_micros: number;
};
type OfficialContentRead = { schema_version: number; topic_version: number; read_at_micros: number; current_wording_version: number | null; current: OfficialRecord | null; past: OfficialRecord[] };
type WorkbenchRead = { claims: { claim_id: string; state: string; review_history: unknown[]; objections: { status: string }[] }[]; relations: unknown[] };

// Exact S-08 and S-02 strings (crates/web/src/agreement.rs, crates/web/src/official.rs).
const onlyRelated = "Only related members can officialize this decision.";
const notConsensus = "Officializing requires explicit agreement from every related member on the current wording at the current topic version.";
const conflictShown = "Officialization was not recorded: the topic, the wording or the statements changed. Reload the decision and preview again.";
const agreementMissing = "Explicit agreement from all related members has not been collected. Silence or a product owner's sole declaration is not consensus.";
const contentIntro = "Official content records what every related member explicitly agreed to. Switching views does not publish or commit content.";
const emptyIntro = "Officialization requires decision consent in the Decision area. Switching views does not publish or commit content.";
const openPointsIntro = "These stay open after officialization; officializing does not resolve or verify them.";
const officializedAs = (official: number) => `Officialized as official version ${official}. Read it in the Official view of the topic workbench.`;
const statusLine = (official: number, wording: number, topic: number) => `Official version ${official} records decision wording v${wording} at Topic v${topic}. Read it in the Official view of the topic workbench.`;
const consensusOn = (wording: number) => `Consensus — all 2 related members agree to wording v${wording}.`;
const agreedBy = ["tracer_observer", "tracer_owner"];
const requestKeys = ["command_id", "topic_id", "topic_version", "wording_version"];
const resultKeys = ["cursor", "official_version"];
const readKeys = ["current", "current_wording_version", "past", "read_at_micros", "schema_version", "topic_version"];
const recordKeys = ["agreed_by", "conditions", "official_version", "officialized_at_micros", "officialized_by", "topic_version", "uncertainty", "wording", "wording_version"];

test("any related member officializes the agreed wording, every member reads it in the official view, and claims keep their states", async ({ browser }) => {
  test.setTimeout(240_000);
  const claims = { coverage: "", written: "", coverageBody: "", writtenBody: "" };
  const fixture = await setup(browser, "official", (directory, topic, unique) => {
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action);
    const evidence = as(handles[0], { RegisterMaterial: { filename: "evidence.md", title: `Pilot evidence ${unique}`, body: `# Pilot evidence ${unique}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    claims.coverageBody = `Pilot covers two teams ${unique}`;
    claims.writtenBody = `Most decisions are written down ${unique}`;
    claims.coverage = as(handles[0], { RecordClaim: { body: claims.coverageBody, form: "Claim", state: "Verified fact", evidence: [{ material_id: evidence, version: 1 }], condition: null, scope: null, review_result: `Checked against the pilot evidence ${unique}` } }).target_id;
    claims.written = as(handles[0], { RecordClaim: { body: claims.writtenBody, form: "Claim", state: "Conditional assumption", evidence: [], condition: `Teams keep a decision log ${unique}`, scope: null, review_result: null } }).target_id;
    as(handles[0], { RelateClaim: { claim_id: claims.coverage, related_claim_id: claims.written, kind: "Disputes" } });
    as(handles[2], { RaiseObjection: { claim_id: claims.written, version: 1, cited_evidence: null, reason: `Slack threads hold decisions ${unique}` } });
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique } = fixture;
    const before = await workbenchRead(owner, fixture.workbenchRequest);
    expect(before.claims).toContainEqual(expect.objectContaining({ claim_id: claims.coverage, state: "Verified fact" }));
    expect(before.claims).toContainEqual(expect.objectContaining({ claim_id: claims.written, state: "Conditional assumption", objections: [expect.objectContaining({ status: "Reviewing" })] }));
    expect(before.relations).toHaveLength(1);
    const flow = await agreeOnWording(fixture, "Agree");
    const t = flow.topicVersion;
    await probe(consultant);

    // A member who is not related sees the same preview but cannot officialize it.
    const consultantPreview = await openPreview(consultant);
    await expect(consultantPreview.getByText(flow.wording, { exact: true })).toBeVisible();
    await expect(consultantPreview.getByRole("heading", { name: "Agreed by", exact: true })).toBeVisible();
    await expect(consultantPreview.getByText(onlyRelated, { exact: true })).toBeVisible();
    await expect(consultant.getByRole("button", { name: "Officialize decision", exact: true })).toHaveCount(0);
    await expect(consultantPreview.getByText(notVerification, { exact: true })).toHaveCount(0);

    // The related member who does not own the topic officializes from the preview.
    const observerPreview = await openPreview(observer);
    await expect(observerPreview.getByText(`Officializing records this wording, its conditions and uncertainty, Topic v${t} and the members who agreed as the decision's official content.`, { exact: true })).toBeVisible();
    await expect(observerPreview.locator("#officialize-not-verification")).toHaveText(notVerification);
    const officialized = await officialize(observer);
    expect(officialized.response.ok(), await officialized.response.text()).toBe(true);
    expect(Object.keys(officialized.payload.request).sort()).toEqual(requestKeys);
    expect(officialized.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t, wording_version: 1 });
    const result = await officialized.response.json();
    expect(Object.keys(result).sort()).toEqual(resultKeys);
    expect(result.official_version).toBe(1);
    const status = observer.locator("#officialization-status");
    await expect(status).toHaveText(officializedAs(1));
    await expect(status).toHaveAttribute("role", "status");
    await expect(status).toBeFocused();
    await expect(previewRegion(observer)).toHaveCount(0);
    await expect(observer.locator("#officialization-error")).toHaveCount(0);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, 1, t));

    // Reopening the preview shows the wording is already official and offers no second officialization.
    const ownerPreview = await openPreview(owner);
    await expect(ownerPreview.getByText(`This wording is already official as official version 1 at Topic v${t}.`, { exact: true })).toBeVisible();
    await expect(owner.getByRole("button", { name: "Officialize decision", exact: true })).toHaveCount(0);
    await ownerPreview.getByRole("button", { name: "Close preview", exact: true }).click();
    await expect(previewRegion(owner)).toHaveCount(0);

    // The bystander's notification is a content-free agreement change for this topic.
    const agreements = async () => (await events(consultant)).filter(entry => entry.notification.kind === "agreement");
    await expect.poll(async () => (await agreements()).length).toBe(1);
    const [notice] = await agreements();
    expect(Object.keys(notice.notification).sort()).toEqual(notificationKeys);
    expect(notice.notification.topic_id).toBe(topic);

    // The bystander reads the official content on the overview without reloading the page.
    await goToArea(consultant, "overview");
    const read = await openOfficialView<OfficialContentRead>(consultant);
    const official = officialContent(consultant);
    await expect(official.getByRole("heading", { level: 2, name: "Official content", exact: true })).toBeVisible();
    await expectExperienceFloor(officialContent(consultant));
    await noSurfaceCodes(consultant);
    await expect(official.getByText(contentIntro, { exact: true })).toBeVisible();
    await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(official.getByText(`Decision wording v1 · Topic v${t}`, { exact: true })).toBeVisible();
    for (const text of [flow.wording, flow.conditions, flow.uncertainty]) await expect(official.getByText(text, { exact: true })).toBeVisible();
    await expect(official.locator("#official-agreed-by > li")).toHaveText(agreedBy);
    await expect(official.getByText(/^Officialized by tracer_observer · .+ UTC$/)).toBeVisible();
    await expect(official.locator("#official-not-verification")).toHaveText(notVerification);
    await expect(official.getByRole("link", { name: "Open decision and consensus", exact: true })).toHaveAttribute("href", routes.decision(topic));
    await expect(official.getByRole("heading", { name: "Unresolved points in this topic", exact: true })).toBeVisible();
    await expect(official.getByText(openPointsIntro, { exact: true })).toBeVisible();
    await expect(official.locator("#official-open-points > li")).toHaveCount(3);
    await expectPoint(official, "objection", `Objection by tracer_consultant to “${claims.writtenBody}” — under review`, topic, claims.written);
    await expectPoint(official, "dispute", `“${claims.coverageBody}” disputes “${claims.writtenBody}” — unresolved`, topic, claims.coverage);
    await expectPoint(official, "conditional", `Conditional assumption: “${claims.writtenBody}”`, topic, claims.written);
    for (const id of ["#official-reconsideration", "#official-not-current"]) await expect(official.locator(id)).toHaveCount(0);
    await expect(official.locator("#official-wording-fact")).toHaveCount(0);
    await expect(official.getByRole("heading", { name: "Past official versions", exact: true })).toHaveCount(0);
    await expect(official.locator("#official-past-versions")).toHaveCount(0);
    await expect(official.getByRole("alert")).toHaveCount(0);
    await expect(official.locator("article")).toHaveCount(0);
    expect(Object.keys(read.value).sort()).toEqual(readKeys);
    expect(read.value).toMatchObject({ schema_version: 1, topic_version: t, current_wording_version: 1, past: [] });
    expect(Object.keys(read.value.current!).sort()).toEqual(recordKeys);
    expect(read.value.current).toMatchObject({
      official_version: 1, wording_version: 1, topic_version: t, wording: flow.wording, conditions: flow.conditions, uncertainty: flow.uncertainty,
      agreed_by: agreedBy, officialized_by: "tracer_observer",
    });
    // Only the test's own marker is a UUID-shaped string; no member, statement, decision, event or content id is returned.
    expect(read.text.replace(read.cursor, "").split(unique).join("")).not.toMatch(uuid);
    for (const secret of [flow.ownerReason, flow.observerReason, flow.ownerAnswer, flow.ownerCheckReason, flow.observerAnswer, flow.observerCheckReason, `Owns pilot scope ${unique}`, `Reviews pilot evidence ${unique}`]) {
      expect(read.text).not.toContain(secret);
    }

    // Every current member reads the same official content.
    for (const page of [owner, observer]) {
      const same = await openOfficialView<OfficialContentRead>(page);
      expect({ ...same.value, read_at_micros: 0 }).toEqual({ ...read.value, read_at_micros: 0 });
      await expect(officialContent(page).locator("#official-current-heading")).toHaveText("Official version 1 (current)");
      await page.getByRole("button", { name: "Exploration view", exact: true }).click();
      await expect(officialContent(page)).toHaveCount(0);
    }

    // An unresolved point leads back to the claim in the exploration view of the evidence and claims area.
    await official.locator('#official-open-points > li[data-point-kind="objection"]').getByRole("link", { name: "Open in exploration view", exact: true }).click();
    await expect(consultant.getByRole("button", { name: "Exploration view", exact: true })).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(consultant)).toHaveCount(0);
    await expect(consultant.locator(`#${recordAnchor("claim", claims.written)}`)).toBeInViewport();

    await noLeaks(consultant, [flow.observerReason, flow.observerAnswer, flow.observerCheckReason, flow.ownerAnswer, flow.ownerCheckReason]);
    await noLeaks(owner, [flow.observerReason, flow.observerAnswer, flow.observerCheckReason]);
    expect(await agreements()).toHaveLength(1);

    // Officializing changed no claim state, review history, objection or relation.
    const after = await workbenchRead(owner, fixture.workbenchRequest);
    expect({ claims: after.claims, relations: after.relations }).toEqual({ claims: before.claims, relations: before.relations });
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${recordAnchor("claim", claims.written)}`).getByText("Conditional assumption · Claim · Contributor: tracer_owner", { exact: true })).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", claims.coverage)}`).getByText("Verified fact · Claim · Contributor: tracer_owner", { exact: true })).toBeVisible();
  } finally { await fixture.close(); }
});

test("officialization is refused without explicit agreement at the current topic version and leaves no record or notification", async ({ browser }) => {
  test.setTimeout(240_000);
  let fence = "";
  const fixture = await setup(browser, "refused", (directory, topic, unique) => { fence = register(directory, topic, `Fence ${unique}`).target_id; });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Hold");
    const t = flow.topicVersion;

    // A hold is not agreement: there is nothing to preview or officialize.
    const opener = previewOpener(observer);
    await expect(decisionPanel(observer).getByText("Not consensus — of 2 related members: 1 agree, 1 hold", { exact: true })).toBeVisible();
    await expect(opener).toHaveAttribute("aria-disabled", "true");
    await expect(opener).toHaveAccessibleDescription(agreementMissing);
    await opener.click({ force: true });
    await expect(previewRegion(observer)).toHaveCount(0);
    await expect(observer.getByRole("button", { name: "Officialize decision", exact: true })).toHaveCount(0);
    await state(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();

    // The topic context changes after the preview: the commit is refused and the preview is invalidated.
    await probe(consultant);
    await openPreview(observer);
    await observer.route("**/*officialize_decision*", async route => {
      workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: fence, version: 1, filename: "fence.md", body: `# Fence revised ${unique}`, reason: `The fence changed the topic ${unique}` } });
      await route.continue();
    }, { times: 1 });
    const refused = await officialize(observer);
    expect(refused.response.ok()).toBe(false);
    expect(refusalCode(await refused.response.text())).toEqual("ContextChanged");
    expect(refused.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t, wording_version: 1 });
    const error = observer.locator("#officialization-error");
    await expect(error).toHaveText(conflictShown);
    await expect(error).toHaveAttribute("role", "alert");
    await expect(observer.locator("#officialization-status")).toHaveCount(0);
    const now = t + 1;
    const invalidation = decisionPanel(observer).getByRole("alert").filter({ hasText: "This preview is no longer valid:" });
    await expect(invalidation).toHaveText(new RegExp(`^This preview is no longer valid: the topic context changed to Topic v${now}\\.`));
    await expectTopicVersion(decisionPanel(observer), now);
    for (const page of [owner, consultant]) await expectTopicVersionOf(decisionPanel(page), decisionPanel(observer));
    await expect(decisionPanel(observer).getByText("Not consensus — of 2 related members: 2 not stated", { exact: true })).toBeVisible();
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveCount(0);
    const empty = await openOfficialView<OfficialContentRead>(observer);
    expect(empty.value).toMatchObject({ topic_version: now, current_wording_version: 1, current: null, past: [] });
    const view = officialContent(observer);
    await expect(view.getByRole("heading", { level: 2, name: "No official content yet", exact: true })).toBeVisible();
    await expect(view.getByText(emptyIntro, { exact: true })).toBeVisible();
    await expect(view.locator("#official-current-heading")).toHaveCount(0);

    // Statements from the earlier topic version do not count, and a member who is not related cannot officialize.
    const stale = { request: { ...refused.payload.request, topic_version: now, command_id: randomUUID() } };
    const notAgreed = await replay(observer, refused.request, stale);
    expect(notAgreed.ok).toBe(false);
    expect(refusalCode(notAgreed.text)).toEqual("OfficializeNeedsAgreement");
    const unrelated = await replay(consultant, refused.request, stale);
    expect(unrelated.ok).toBe(false);
    expect(refusalCode(unrelated.text)).toEqual("OfficializeOnlyRelated");

    // None of the three refusals notified anyone: a later fence arrives (on the evidence and claims area) without an agreement change.
    await goToArea(consultant, "evidence");
    await expect.poll(async () => (await kinds(consultant)).includes("material")).toBe(true);
    const seen = (await kinds(consultant)).filter(kind => kind === "material").length;
    const fenceTitle = `Second fence ${unique}`;
    register(directory, topic, fenceTitle);
    await expect.poll(async () => (await kinds(consultant)).filter(kind => kind === "material").length).toBeGreaterThan(seen);
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    expect(await kinds(consultant)).not.toContain("agreement");
    await goToArea(consultant, "decision");
    const unchanged = await reloadReflected<OfficialContentRead>(observer, view, "Reload official content", "read_official_content_reflected");
    expect(unchanged).toMatchObject({ topic_version: now, current: null, past: [] });
    await expect(view.getByRole("heading", { level: 2, name: "No official content yet", exact: true })).toBeVisible();

    // Both related members align and agree again at the current topic version; then officializing succeeds. The observer keeps the
    // decision area (and its invalidated preview) open and checks understanding in a second tab of the same session.
    await goToArea(owner, "understanding");
    const observerUnderstanding = await observer.context().newPage();
    await openUnderstanding(observerUnderstanding, topic);
    for (const page of [owner, observerUnderstanding]) await expectTopicVersionOf(understanding(page), decisionPanel(observer));
    await checkUnderstanding(owner, flow.question, flow.ownerAnswer, flow.ownerCheckReason);
    await checkUnderstanding(observerUnderstanding, flow.question, flow.observerAnswer, flow.observerCheckReason);
    await observerUnderstanding.close();
    await goToArea(owner, "decision");
    await state(owner, "Agree", "RelatedMembers", flow.ownerReason);
    await state(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();
    await expect(invalidation).toBeVisible();
    await invalidation.getByRole("button", { name: "Close", exact: true }).click();
    await expect(invalidation).toHaveCount(0);
    await expect(opener).toBeFocused();
    const preview = await openPreview(observer);
    await expect(preview.getByText(`Decision wording v1 · Topic v${now}`, { exact: true })).toBeVisible();
    // Commit the request but lose its acknowledgement. The live official status
    // must not remove the UI action that confirms the exact retained command.
    let lost: { body: string; result: { official_version: number; cursor: string } } | undefined;
    await observer.route("**/*officialize_decision*", async route => {
      const body = route.request().postData();
      expect(body).not.toBeNull();
      const response = await route.fetch();
      expect(response.ok(), await response.text()).toBe(true);
      lost = { body: body!, result: await response.json() };
      await route.abort("failed");
    }, { times: 1 });
    await preview.getByRole("button", { name: "Officialize decision", exact: true }).click();
    await expect(error).toHaveText("Outcome unknown: officialization may or may not have been recorded. Officialize again to confirm; the same request is reused.");
    expect(lost).toBeDefined();
    expect(lost!.result.official_version).toBe(1);
    expect(JSON.parse(lost!.body).request).toEqual({ command_id: commandId, topic_id: topic, topic_version: now, wording_version: 1 });
    expect(JSON.parse(lost!.body).request.command_id).not.toBe(refused.payload.request.command_id);
    await expect(observer.locator("#decision-official-status")).toHaveText(statusLine(1, 1, now));
    await expect(preview.getByText(`This wording is already official as official version 1 at Topic v${now}.`, { exact: true })).toBeVisible();
    await expect(observer.getByRole("button", { name: "Officialize decision", exact: true })).toHaveCount(0);
    const recovery = decisionPanel(observer).getByRole("button", { name: "Officialize again to confirm", exact: true });
    await expect(recovery).toBeEnabled();
    const [receipt] = await Promise.all([
      observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("officialize_decision")),
      recovery.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    const accepted = { response: receipt, request: receipt.request(), payload: receipt.request().postDataJSON() as OfficializePayload };
    expect(accepted.request.postData()).toBe(lost!.body);
    expect(await accepted.response.json()).toEqual(lost!.result);
    const success = observer.locator("#officialization-status");
    await expect(success).toHaveText(officializedAs(1));
    await expect(success).toBeFocused();
    await expect(recovery).toHaveCount(0);
    await expect(error).toHaveCount(0);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(view.getByText(`Decision wording v1 · Topic v${now}`, { exact: true })).toBeVisible();
    for (const id of ["#official-reconsideration", "#official-not-current"]) await expect(view.locator(id)).toHaveCount(0);

    // Retrying the successful request returns its receipt and records nothing new.
    const again = await replay(observer, accepted.request, accepted.payload);
    expect(again.ok, again.text).toBe(true);
    expect(JSON.parse(again.text).official_version).toBe(1);
    const settled = await reloadReflected<OfficialContentRead>(observer, view, "Reload official content", "read_official_content_reflected");
    expect(settled.current).toMatchObject({ official_version: 1, wording_version: 1, topic_version: now, officialized_by: "tracer_observer" });
    expect(settled.past).toEqual([]);
  } finally { await fixture.close(); }
});

test("a revised wording agreed again becomes official version 2 while official version 1 stays readable as a past version", async ({ browser }) => {
  test.setTimeout(240_000);
  let fence = "";
  const fixture = await setup(browser, "history", (directory, topic, unique) => { fence = register(directory, topic, `Fence ${unique}`).target_id; });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, topic, unique } = fixture;
    const flow = await agreeOnWording(fixture, "Agree");
    const t = flow.topicVersion;

    await openPreview(owner);
    const first = await officialize(owner);
    expect(first.response.ok(), await first.response.text()).toBe(true);
    expect((await first.response.json()).official_version).toBe(1);
    await expect(owner.locator("#officialization-status")).toHaveText(officializedAs(1));
    await expect(observer.locator("#decision-official-status")).toHaveText(statusLine(1, 1, t));
    await openOfficialView(observer);
    const view = officialContent(observer);
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(view.getByText(/^Officialized by tracer_owner · .+ UTC$/)).toBeVisible();
    await expect(view.locator("#official-wording-fact")).toHaveCount(0);

    // A revision under discussion leaves version 1 current and says so, live.
    const revised = `Officialize a two-team pilot ${unique}`;
    const revise = await form(decisionPanel(owner), "Revise wording");
    await expect(revise.getByLabel("Decision wording", { exact: true })).toHaveValue(flow.wording);
    await revise.getByLabel("Decision wording", { exact: true }).fill(revised);
    await revise.getByLabel("Reason for revision", { exact: true }).fill(`Limit the pilot to two teams ${unique}`);
    await submitTo(owner, revise, "Revise wording", "agreement");
    for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: new RegExp(`^Decision wording v2 · Topic v${t}$`) })).toBeVisible();
    await expect(view.locator("#official-wording-fact")).toHaveText("Decision wording v2 is being discussed in the Decision area. The official content is still decision wording v1.");
    await expect(view.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
    await expect(view.getByText(`Decision wording v1 · Topic v${t}`, { exact: true })).toBeVisible();
    await expect(view.getByText(flow.wording, { exact: true })).toBeVisible();
    for (const id of ["#official-reconsideration", "#official-not-current"]) await expect(view.locator(id)).toHaveCount(0);
    await expect(observer.locator("#decision-official-status")).toHaveText(statusLine(1, 1, t));

    // The topic version did not change, so both alignments still allow agreeing to v2.
    await state(owner, "Agree", "RelatedMembers", `Owner agrees to the two-team pilot ${unique}`);
    await state(observer, "Agree", "Holder", flow.observerReason);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(2), { exact: true })).toBeVisible();
    await openPreview(observer);
    const second = await officialize(observer);
    expect(second.response.ok(), await second.response.text()).toBe(true);
    expect(second.payload.request).toEqual({ command_id: commandId, topic_id: topic, topic_version: t, wording_version: 2 });
    expect((await second.response.json()).official_version).toBe(2);
    await expect(observer.locator("#officialization-status")).toHaveText(officializedAs(2));
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, 2, t));

    await openOfficialView(owner);
    await openOfficialView(consultant);
    const past = `Official version 1 · Decision wording v1 · Topic v${t} — replaced by official version 2`;
    const pastLines = [flow.wording, `Conditions: ${flow.conditions}`, `Uncertainty: ${flow.uncertainty}`, `Agreed by: ${agreedBy.join(", ")}`, /^Officialized by tracer_owner · .+ UTC$/];
    const expectHistory = async (official: Locator, heading = "Official version 2 (current)") => {
      await expect(official.locator("#official-current-heading")).toHaveText(heading);
      await expect(official.getByText(`Decision wording v2 · Topic v${t}`, { exact: true })).toBeVisible();
      await expect(official.getByText(revised, { exact: true })).toBeVisible();
      await expect(official.locator("#official-agreed-by > li")).toHaveText(agreedBy);
      await expect(official.getByText(/^Officialized by tracer_observer · .+ UTC$/)).toBeVisible();
      await expect(official.getByRole("heading", { name: "Past official versions", exact: true })).toBeVisible();
      await expect(official.locator("#official-past-versions > li")).toHaveCount(1);
      const earlier = official.locator("#official-past-versions > li#official-version-1");
      await expect(earlier).toContainText(past);
      await expect(earlier.locator("p")).toHaveText(pastLines);
      await expect(official.locator("#official-wording-fact")).toHaveCount(0);
    };
    for (const page of fixture.pages) {
      await expectHistory(officialContent(page));
      for (const id of ["#official-reconsideration", "#official-not-current"]) await expect(officialContent(page).locator(id)).toHaveCount(0);
    }

    // A later recorded topic change opens reconsideration 1 of official version 2 and leaves both official versions as recorded.
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: fence, version: 1, filename: "fence.md", body: `# Fence revised ${unique}`, reason: `The fence changed the topic ${unique}` } });
    for (const page of fixture.pages) {
      await expect(officialContent(page).locator("#official-reconsideration")).toHaveText(`This is the past agreement, recorded at Topic v${t}. Reconsideration 1 opened at Topic v${t + 1} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.`);
      await expectHistory(officialContent(page), "Official version 2 (under reconsideration)");
    }
    const settled = await reloadReflected<OfficialContentRead>(observer, view, "Reload official content", "read_official_content_reflected");
    expect(settled).toMatchObject({ topic_version: t + 1, current_wording_version: 2 });
    expect(settled.current).toMatchObject({ official_version: 2, wording_version: 2, topic_version: t, wording: revised, officialized_by: "tracer_observer" });
    expect(settled.past).toEqual([expect.objectContaining({ official_version: 1, wording_version: 1, topic_version: t, wording: flow.wording, conditions: flow.conditions, uncertainty: flow.uncertainty, agreed_by: agreedBy, officialized_by: "tracer_owner" })]);
  } finally { await fixture.close(); }
});

/** A fresh authorized workbench read through the page's own session and the captured request shape. */
async function workbenchRead(page: Page, request: Request): Promise<WorkbenchRead> {
  const read = await replay(page, request, request.postDataJSON());
  expect(read.ok, read.text).toBe(true);
  const body = JSON.parse(read.text);
  expect(body.status).toBe("ready");
  return body.value;
}

async function expectPoint(official: Locator, kind: string, text: string, topic: string, claim: string) {
  const point = official.locator(`#official-open-points > li[data-point-kind="${kind}"]`);
  await expect(point).toHaveCount(1);
  await expect(point).toHaveText(new RegExp(`^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*Open in exploration view$`));
  await expect(point.getByRole("link", { name: "Open in exploration view", exact: true })).toHaveAttribute("href", `${routes.evidence(topic)}#${recordAnchor("claim", claim)}`);
}
