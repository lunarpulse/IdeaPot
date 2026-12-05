import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import type { ClaimDraftRead } from "./support";
import {
  claimAdoptionNotice, claimAiOrigin, claimDraftCitationRows, claimDraftItem, claimDraftItems, claimDraftNotAdoptable, claimDraftProvenance,
  claimDraftBlocked, claimDraftDetach, claimDraftDiscardConfirm, claimDraftRequestOf, claimDraftReviewButton, claimDraftsRevoked, claimDraftSession, claimDraftSource, claimDraftText, claimDrafts, claimFormElement, commitWorkbench, form,
  events, jobDirectly, jobRefusal, kinds, noLeaks, openEvidence, openMembersFixture, openSession, privateSession, probe, remaining, replay, requestClaimDraft,
  registerMaterial, seedTopic, signInMembers, withClaimDraftRequest, workbench, workbenchRoot, workbenchValue,
} from "./support";
import type { MembersFixture } from "./support";

if (!process.env.IDEAPOT_CLI || [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD].some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}

type SessionRead = { session_id: string; claim_drafts?: ClaimDraftRead[] } & Record<string, unknown>;
type Seeded = {
  topic: string; tag: string; unique: string;
  shared: { id: string; title: string; body: string };
  decoy: { id: string; title: string; body: string };
  mine: { id: string; title: string; body: string };
  observerOnly: { id: string };
  baselineClaim: string;
};

/** Seeds a topic with one citable topic-wide material, a decoy, an owner-only material and an observer-only material, plus one human claim by the owner. */
function seed(fixture: MembersFixture, label: string): Seeded {
  const { directory, tag, unique } = fixture;
  const topic = seedTopic(directory, `${label}-${unique}`, {
    owner: "tracer_owner", title: `${label} ${unique}`, purpose: "Draft claims from selected sources", members: ["tracer_observer"],
    related: [{ handle: "tracer_owner", reason: `Owns the pilot ${unique}` }],
  });
  const shared = { title: `Interview log ${tag}`, body: `가나다 ${tag} Interviews found the intake form slow ${unique}` };
  const decoy = { title: `Decoy source ${tag}`, body: `Decoy secret passage ${unique}` };
  const mine = { title: `Owner notes ${tag}`, body: `Owner-only passage ${unique}` };
  const register = (as: string, title: string, body: string, audience: string) =>
    registerMaterial(directory, topic, as, { filename: `${title.replaceAll(" ", "-")}.md`, title, body, audience }).target_id;
  const ids = {
    shared: register("tracer_owner", shared.title, shared.body, "Topic members"),
    decoy: register("tracer_owner", decoy.title, decoy.body, "Topic members"),
    mine: register("tracer_owner", mine.title, mine.body, "Only me"),
    observerOnly: register("tracer_observer", `Observer notes ${tag}`, `Observer-only passage ${unique}`, "Only me"),
  };
  const baselineClaim = workbench(directory, topic, "tracer_owner", { RecordClaim: {
    body: `Baseline human claim ${unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null,
  } }).target_id;
  return {
    topic, tag, unique, baselineClaim,
    shared: { id: ids.shared, ...shared }, decoy: { id: ids.decoy, ...decoy }, mine: { id: ids.mine, ...mine }, observerOnly: { id: ids.observerOnly },
  };
}

async function open(fixture: MembersFixture, seeded: Seeded): Promise<[Page, Page]> {
  const [owner, observer] = fixture.pages;
  await signInMembers(fixture.pages.slice(0, 2));
  for (const page of [owner, observer]) await openEvidence(page, seeded.topic);
  await openSession(owner);
  return [owner, observer];
}

const questions = async (page: Page) => Number((await remaining(page).innerText()).match(/\d+$/)![0]);

test("a private claim draft cites an exact byte range, records nothing until the owner submits their own form and state, and then is a human claim marked AI-proposed", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await openMembersFixture(browser, "claim-draft");
  try {
    const seeded = seed(fixture, "claim-draft");
    const { topic, unique, shared, decoy } = seeded;
    const [owner, observer] = await open(fixture, seeded);
    // An independent notification stream of the observer; its first frame proves it is live before anything is generated.
    await probe(observer);
    await expect.poll(async () => (await events(observer)).length).toBeGreaterThan(0);
    const before = await questions(owner);
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;
    expect(claimsBefore.map(claim => claim.claim_id)).toEqual([seeded.baselineClaim]);
    const baseline = claimsBefore[0];
    expect(baseline.ai_proposed ?? false).toBe(false);

    // The region names its purpose, nothing is requested without a chosen source.
    await expect(claimDrafts(owner).getByRole("heading", { name: "AI claim drafts", exact: true })).toBeVisible();
    await expect(claimDraftItems(owner)).toHaveCount(0);
    for (const title of [shared.title, decoy.title, seeded.mine.title]) await expect(claimDraftSource(owner, title)).not.toBeChecked();
    await expect(claimDraftSource(owner, `Observer notes ${seeded.tag}`)).toHaveCount(0);

    // One explicit request from exactly the chosen version.
    await claimDraftSource(owner, shared.title).check();
    const sent = await requestClaimDraft(owner);
    const session = await claimDraftSession<SessionRead>(owner, sent.response);
    const request = claimDraftRequestOf(sent.payload);
    expect(Object.keys(request).sort()).toEqual(["command_id", "materials", "session_id"]);
    expect(request.materials).toEqual([{ material_id: shared.id, version: 1 }]);
    expect(request.session_id).toBe(session.session_id);

    // The stored private draft: exact material version and byte range of one excerpt, what the AI was given, and how to read it.
    expect(session.claim_drafts).toHaveLength(1);
    const draft = session.claim_drafts![0];
    expect(Object.keys(draft).sort()).toEqual(["citations", "inputs_used", "perspective_omissions", "proposal_id", "status", "text", "topic_recordable"]);
    expect(draft.text).toBeTruthy();
    expect(draft.inputs_used).toBe(1);
    expect(draft.topic_recordable).toBe(true);
    expect(Object.keys(draft.perspective_omissions!).sort()).toEqual(["condition", "objection", "uncertainty", "unresolved_dissent"]);
    expect(draft.citations).toHaveLength(1);
    const [cite] = draft.citations;
    expect(cite.material).toEqual({ material_id: shared.id, version: 1 });
    expect(cite.excerpt.length).toBeGreaterThan(0);
    expect(shared.body.startsWith(cite.excerpt)).toBe(true);
    expect(cite.start_byte).toBe(0);
    expect(cite.end_byte).toBe(Buffer.byteLength(cite.excerpt));
    expect(Buffer.from(shared.body).subarray(cite.start_byte, cite.end_byte).toString()).toBe(cite.excerpt);
    expect(JSON.stringify(session)).not.toContain(decoy.body);
    expect(JSON.stringify(session)).not.toContain(seeded.mine.body);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);

    const item = claimDraftItem(owner, draft.proposal_id);
    await expect(item).toHaveAttribute("data-claim-draft-status", "current");
    await expect(item).toHaveAttribute("data-topic-recordable", "true");
    await expect(claimDraftProvenance(owner, draft.proposal_id)).toBeVisible();
    await expect(claimDraftText(owner, draft.proposal_id)).toHaveText(draft.text!);
    await expect(claimDraftCitationRows(owner, draft.proposal_id)).toHaveCount(1);
    await expect(claimDraftCitationRows(owner, draft.proposal_id).first()).toContainText(shared.title);
    await expect(claimDraftCitationRows(owner, draft.proposal_id).first()).toContainText(cite.excerpt);

    // Nobody else sees the draft, and generating one recorded no claim.
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    const observerBefore = await workbenchValue(observer, topic);
    expect(observerBefore.value.claims.map(claim => claim.claim_id)).toEqual([seeded.baselineClaim]);
    await expect(claimDraftItems(observer)).toHaveCount(0);
    await noLeaks(observer, [draft.text!, draft.proposal_id, session.session_id]);
    expect(await kinds(observer)).not.toContain("ai_session");

    // Reviewing only fills the existing claim form: its own form and state stay for the human to choose.
    await claimDraftReviewButton(owner, draft.proposal_id).click();
    const record = claimFormElement(owner);
    await expect(record.getByLabel("Claim body", { exact: true })).toHaveValue(draft.text!);
    await expect(record.getByLabel("Contribution form", { exact: true })).toHaveValue("");
    await expect(record.getByLabel("Verification state", { exact: true })).toHaveValue("");
    await expect(record.getByLabel(`${shared.title} v1`, { exact: true })).toBeChecked();
    await expect(claimAdoptionNotice(owner)).toBeVisible();
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    expect((await workbenchValue(observer, topic)).value.claims).toEqual(observerBefore.value.claims);

    // The human edits the text, chooses form and state, and submits the existing form.
    const edited = `Intake slows the pilot (human wording ${unique})`;
    await record.getByLabel("Claim body", { exact: true }).fill(edited);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Insight" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    const [submitted] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
      record.locator("#record-claim-submit").click(),
    ]);
    expect(submitted.ok(), await submitted.text()).toBe(true);
    const adopt = (submitted.request().postDataJSON() as { request: { command_id: string; topic_id: string; action: { AdoptClaimDraft: Record<string, unknown> & { claim: Record<string, unknown> } } } }).request;
    expect(Object.keys(adopt.action)).toEqual(["AdoptClaimDraft"]);
    expect(adopt.topic_id).toBe(topic);
    expect(adopt.action.AdoptClaimDraft).toMatchObject({
      session_id: session.session_id, proposal_id: draft.proposal_id,
      claim: { body: edited, form: "Insight", state: "Uncertainty", evidence: [{ material_id: shared.id, version: 1 }], condition: null, scope: null, review_result: null },
    });

    // Exactly one new claim: the human body, the human's own choices, the human contributor, only the AI marker.
    await expect.poll(async () => (await workbenchValue(owner, topic)).value.claims.length, { timeout: 30_000 }).toBe(2);
    const claims = (await workbenchValue(owner, topic)).value.claims;
    const adopted = claims.find(claim => claim.claim_id !== seeded.baselineClaim)!;
    expect(adopted).toMatchObject({ body: edited, form: "Insight", state: "Uncertainty", contributor: baseline.contributor, ai_proposed: true, evidence: [{ material_id: shared.id, version: 1 }] });
    // Resending the very same command returns its recorded result and writes no second claim.
    const again = await replay(owner, submitted.request(), submitted.request().postDataJSON());
    expect(again.ok, again.text).toBe(true);
    expect((await workbenchValue(owner, topic)).value.claims).toHaveLength(2);
    // Adoption used no model budget.
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${before - 1}`);

    // The topic sees a normal human claim with the origin marker alone: no session, proposal or unadopted draft.
    await expect(claimAiOrigin(observer, adopted.claim_id)).toBeVisible({ timeout: 30_000 });
    const observerAfter = await workbenchValue(observer, topic);
    const seen = observerAfter.value.claims.find(claim => claim.claim_id === adopted.claim_id)!;
    expect(seen).toMatchObject({ body: edited, contributor: baseline.contributor, ai_proposed: true });
    for (const secret of [draft.proposal_id, session.session_id, draft.text!]) expect(observerAfter.text).not.toContain(secret);
    await noLeaks(observer, [draft.proposal_id, session.session_id, draft.text!]);
    await expect(claimDraftItems(observer)).toHaveCount(0);
    expect(await privateSession<SessionRead>(observer)).toBeNull();
  } finally { await fixture.close(); }
});

test("a draft from a source only the owner reads is private and usable but cannot become a topic claim, even by a forged adoption", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await openMembersFixture(browser, "claim-draft-private");
  try {
    const seeded = seed(fixture, "claim-draft-private");
    const { topic, mine, shared, unique } = seeded;
    const [owner, observer] = await open(fixture, seeded);

    // A normal human record gives the exact transport of workbench commands to forge from.
    const plain = await form(workbenchRoot(owner), "Record claim");
    await plain.getByLabel("Claim body").fill(`Plain human claim ${unique}`);
    await plain.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await plain.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const human = await commitWorkbench<{ RecordClaim: Record<string, unknown> }>(owner, plain, "Record claim");
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;
    expect(claimsBefore).toHaveLength(2);

    // Mixed selection: the owner-only source is read by the model; the draft stays private.
    await claimDraftSource(owner, shared.title).check();
    await claimDraftSource(owner, mine.title).check();
    const sent = await requestClaimDraft(owner);
    const session = await claimDraftSession<SessionRead>(owner, sent.response);
    expect(session.claim_drafts).toHaveLength(1);
    const draft = session.claim_drafts![0];
    expect(draft.inputs_used).toBe(2);
    expect(draft.topic_recordable).toBe(false);
    expect(draft.text).toBeTruthy();
    await expect(claimDraftItem(owner, draft.proposal_id)).toHaveAttribute("data-claim-draft-status", "current");
    await expect(claimDraftItem(owner, draft.proposal_id)).toHaveAttribute("data-topic-recordable", "false");
    await expect(claimDraftText(owner, draft.proposal_id)).toHaveText(draft.text!);
    await expect(claimDraftNotAdoptable(owner, draft.proposal_id)).toBeVisible();
    await expect(claimDraftReviewButton(owner, draft.proposal_id)).toHaveCount(0);
    await expect(claimAdoptionNotice(owner)).toHaveCount(0);

    // Editing citations cannot help: a forged adoption of this exact proposal is refused and writes nothing.
    const forgedClaim = { body: `Forged adoption ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: shared.id, version: 1 }], condition: null, scope: null, review_result: null };
    const forged = await replay(owner, human.request, {
      request: { command_id: randomUUID(), topic_id: topic, action: { AdoptClaimDraft: { session_id: session.session_id, proposal_id: draft.proposal_id, claim: forgedClaim } } },
    });
    expect(forged.ok, forged.text).toBe(false);
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);
    expect((await workbenchValue(observer, topic)).value.claims.map(claim => claim.claim_id)).toEqual(claimsBefore.map(claim => claim.claim_id));

    // Nothing of the owner-only source or the draft reaches the other member.
    await noLeaks(observer, [draft.text!, draft.proposal_id, mine.body, mine.title]);
    await expect(claimDraftItems(observer)).toHaveCount(0);
    expect((await workbenchValue(observer, topic)).text).not.toContain(mine.body);
  } finally { await fixture.close(); }
});

test("a selection holding an unreadable, missing or empty source is refused before the model with one indistinguishable answer and keeps the session budget", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await openMembersFixture(browser, "claim-draft-refused");
  try {
    const seeded = seed(fixture, "claim-draft-refused");
    const { topic, shared, observerOnly } = seeded;
    const [owner] = await open(fixture, seeded);

    // Capture the app's own transport with one real request, then forge variations of it.
    await claimDraftSource(owner, shared.title).check();
    const sent = await requestClaimDraft(owner);
    const session = await claimDraftSession<SessionRead>(owner, sent.response);
    const left = await questions(owner);
    const drafts = session.claim_drafts!.length;
    const resend = (materials: { material_id: string; version: number }[]) =>
      withClaimDraftRequest(sent.payload, { session_id: claimDraftRequestOf(sent.payload).session_id, command_id: randomUUID(), materials });

    // The observer's own "Only me" material and a material that does not exist read the same to the owner.
    const inaccessible = await jobRefusal(owner, sent.request, resend([{ material_id: observerOnly.id, version: 1 }]));
    const missing = await jobRefusal(owner, sent.request, resend([{ material_id: randomUUID(), version: 1 }]));
    expect(inaccessible).toBe(missing);
    // One bad source refuses the whole selection: no subset is sent and nothing is stored.
    const mixed = await jobRefusal(owner, sent.request, resend([{ material_id: shared.id, version: 1 }, { material_id: observerOnly.id, version: 1 }]));
    expect(mixed).toBe(inaccessible);
    // A version that does not exist and an empty selection are refused too.
    await jobRefusal(owner, sent.request, resend([{ material_id: shared.id, version: 99 }]));
    await jobRefusal(owner, sent.request, resend([]));

    const stored = await privateSession<SessionRead>(owner);
    expect(stored!.claim_drafts ?? []).toHaveLength(drafts);
    expect(JSON.stringify(stored)).not.toContain(observerOnly.id);
    await owner.reload();
    await openSession(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    expect((await workbenchValue(owner, topic)).value.claims.map(claim => claim.claim_id)).toEqual([seeded.baselineClaim]);

    // The original command replays its stored draft without a second one or another question.
    const replayed = await jobDirectly(owner, sent.request, sent.payload);
    expect(replayed.filter(frame => frame.frame === "Progress")).toHaveLength(0);
    expect((await privateSession<SessionRead>(owner))!.claim_drafts).toHaveLength(drafts);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left}`);
    await expect(claimDraftItems(owner)).toHaveCount(drafts);
  } finally { await fixture.close(); }
});

test("withdrawing the source of a draft loaded in the editor removes every trace of the draft and edits, and only an explicit discard returns a blank editor that cannot send AI text", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await openMembersFixture(browser, "claim-draft-withdrawn");
  try {
    const seeded = seed(fixture, "claim-draft-withdrawn");
    const { topic, unique, tag } = seeded;
    const echo = { title: `Echo source ${tag}`, body: `ECHO-ECHO-ECHO-${unique}` };
    const echoId = registerMaterial(fixture.directory, topic, "tracer_owner", { filename: "echo.md", title: echo.title, body: echo.body, audience: "Topic members" }).target_id;
    const [owner] = await open(fixture, seeded);
    const claimsBefore = (await workbenchValue(owner, topic)).value.claims;

    await claimDraftSource(owner, echo.title).check();
    const sent = await requestClaimDraft(owner);
    const session = await claimDraftSession<SessionRead>(owner, sent.response);
    const draft = session.claim_drafts![0];
    const [cite] = draft.citations;
    expect(cite.material).toEqual({ material_id: echoId, version: 1 });
    expect(cite.excerpt.length).toBeGreaterThanOrEqual(8);

    // The draft loads in the existing editor, and the human edits it and fills their own choices.
    await claimDraftReviewButton(owner, draft.proposal_id).click();
    const record = claimFormElement(owner);
    const suffix = ` (checked by the team ${unique})`;
    const mixed = `${draft.text}${suffix}`;
    await record.getByLabel("Claim body", { exact: true }).fill(mixed);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Insight" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    await expect(record.getByLabel(`${echo.title} v1`, { exact: true })).toBeChecked();

    // The source is withdrawn: the draft is revoked and the editor shrinks to its recovery shell, with no draft or edit in the page.
    workbench(fixture.directory, topic, "tracer_owner", { WithdrawMaterial: { material_id: echoId, reason: `Echo source withdrawn ${unique}` } });
    await expect(claimDraftsRevoked(owner)).toHaveCount(1, { timeout: 30_000 });
    await expect(claimDraftBlocked(owner)).toBeVisible();
    await expect(claimDraftBlocked(owner)).toContainText("withdrawn or can no longer be read");
    await expect(record.getByLabel("Claim body", { exact: true })).toHaveCount(0);
    await expect(record.locator("#record-claim-submit")).toHaveCount(0);
    await expect(record).not.toContainText(echo.title);
    await expect(record).not.toContainText(mixed);
    await noLeaks(owner, [draft.text!, mixed, suffix, cite.excerpt, draft.proposal_id, echo.body]);
    expect((await privateSession<SessionRead>(owner))!.claim_drafts![0]).toMatchObject({ status: "revoked", text: null, citations: [] });
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);

    // Only an explicit, confirmed discard gives a blank editor; nothing was recorded by the withdrawal.
    await claimDraftDetach(owner).click();
    await expect(claimDraftBlocked(owner)).toBeVisible();
    await claimDraftDiscardConfirm(owner).click();
    await expect(claimAdoptionNotice(owner)).toHaveCount(0);
    await expect(record.getByLabel("Claim body", { exact: true })).toHaveValue("");
    await expect(record.getByLabel("Contribution form", { exact: true })).toHaveValue("");
    await expect(record.getByLabel("Verification state", { exact: true })).toHaveValue("");
    await noLeaks(owner, [draft.text!, mixed, suffix, cite.excerpt, draft.proposal_id]);
    expect((await workbenchValue(owner, topic)).value.claims).toEqual(claimsBefore);

    // The blank editor sends nothing as it is; a new human submission is an ordinary claim, not an adoption.
    const posts: string[] = [];
    owner.on("request", request => { if (request.method() === "POST" && request.url().includes("submit_workbench")) posts.push(request.postData() ?? ""); });
    await record.locator("#record-claim-submit").click();
    await expect(record.getByRole("alert")).toBeVisible();
    expect(posts).toHaveLength(0);
    const own = `My own wording ${unique}`;
    await record.getByLabel("Claim body", { exact: true }).fill(own);
    await record.getByLabel("Contribution form", { exact: true }).selectOption({ label: "Claim" });
    await record.getByLabel("Verification state", { exact: true }).selectOption({ label: "Uncertainty" });
    const [submitted] = await Promise.all([
      owner.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
      record.locator("#record-claim-submit").click(),
    ]);
    expect(submitted.ok(), await submitted.text()).toBe(true);
    expect(posts).toHaveLength(1);
    const { action } = (submitted.request().postDataJSON() as { request: { action: Record<string, { body: string; evidence: unknown[] }> } }).request;
    expect(Object.keys(action)).toEqual(["RecordClaim"]);
    expect(action.RecordClaim).toMatchObject({ body: own, evidence: [] });
    for (const text of [draft.text!, suffix, cite.excerpt, draft.proposal_id]) expect(posts[0]).not.toContain(text);
    await expect.poll(async () => (await workbenchValue(owner, topic)).value.claims.length, { timeout: 30_000 }).toBe(claimsBefore.length + 1);
    const recorded = (await workbenchValue(owner, topic)).value.claims.find(claim => !claimsBefore.some(known => known.claim_id === claim.claim_id))!;
    expect(recorded).toMatchObject({ body: own, form: "Claim", state: "Uncertainty" });
    expect(recorded.ai_proposed ?? false).toBe(false);
  } finally { await fixture.close(); }
});
