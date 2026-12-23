import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import {
  attentionText, checkUnderstanding, decisionPanel, disclosure, events, expectActionAllowed, expectTopicVersion, expectTopicVersionOf, feedbackMessage, form, formOpener,
  goToArea, keyQuestions, kinds, loseAgreementAcknowledgement, notificationKeys, officialContent, opened, openDecision, openOfficialView, openTopicAttention, premiseBox,
  premiseStatus, probe, readAgainReflected, recordAnchor, register, replay, seedPremiseClaims, seedTopic, shownTopicVersion, signIn, stateDecision, submitTo, summaryOf, topicVersion,
  understanding, uuids, workbench, refusalCode,
} from "./support";
import type { PremiseClaims } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type PremiseChange = { topic_version: number; premise_claim_id: string; text: string; path: string[] };
type AgreementRead = {
  topic_id: string; topic_version: number;
  decision: { wording_version: number; earlier_versions: unknown[]; premises?: { claim_id: string; claim: string; state: string }[]; premise_review?: { review_needed: boolean; changes: PremiseChange[] } } | null;
  premise_candidates?: { claim_id: string }[];
};
type DecisionAction = { topic_version: number; wording: string; premises?: string[]; wording_version?: number };
type AgreementBody = { request: { command_id: string; topic_id: string; action: { ProposeDecision?: DecisionAction; ReviseDecision?: DecisionAction } } };
type OfficialContentRead = { current: { wording: string; premises?: unknown[] } | null };
type Fixture = { directory: string; unique: string; topic: string; claims: PremiseClaims; pages: Page[]; workbenchRequest: Request; close: () => Promise<void> };

// Exact S-08, S-02 and attention strings (crates/web/src/agreement.rs, crates/web/src/official.rs, crates/application/src/services/premise.rs).
const conditional = "Conditional assumption";
const attentionReason = "Reason: A premise of the decision changed — review needed.";
const notRelated = "Only related members can propose wording or state on this decision.";
const foreignPremise = "Choose premises from this topic's claims.";
const consensusOn = (wording: number) => `Consensus — all 2 related members agree to wording v${wording}.`;
const statusNeeded = (wording: number, topic: number) => `Premise changed — review needed. A premise of decision wording v${wording} changed at Topic v${topic}.`;
const statusReviewed = (wording: number, topic: number) => `Premise changed at Topic v${topic}. Every related member stated on decision wording v${wording} again since.`;
const reconsiderationOpen = (agreed: number, openedAt: number) =>
  `This is the past agreement, recorded at Topic v${agreed}. Reconsideration 1 opened at Topic v${openedAt} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.`;

test("a linked premise's chain change advances the topic for every member, and stating again resolves it", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser, "chain", () => {});
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { claims, unique } = fixture;
    const question = await align(fixture);
    const proposed = await propose(fixture, `Adopt a written-decision pilot ${unique}`, [claims.text.p]);
    expect(proposed.action.premises).toEqual([claims.p]);
    const t = proposed.topicVersion;
    for (const page of fixture.pages) {
      const premises = decisionPanel(page).locator("#decision-premises > li");
      await expect(premises).toHaveCount(1);
      await expect(premises).toHaveAttribute("data-premise-state", conditional);
      await expect(premises).toContainText(`${conditional}: “${claims.text.p}” Condition: ${claims.text.pCondition}`);
      await expect(premises.getByRole("link", { name: "Open premise", exact: true })).toHaveAttribute("href", `#${recordAnchor("claim", claims.p)}`);
    }
    // The consultant reads the same premise list (above) but is offered no wording form or premise choices.
    await expect(decisionPanel(owner).locator("legend", { hasText: "Premises (optional)" })).toHaveCount(1);
    await expect(decisionPanel(consultant).getByText(notRelated, { exact: true })).toBeVisible();
    await expect(formOpener(decisionPanel(owner), "Revise wording")).toHaveCount(1);
    await expect(formOpener(decisionPanel(consultant), "Revise wording")).toHaveCount(0);
    await expect(formOpener(decisionPanel(consultant), "Propose decision wording")).toHaveCount(0);
    await expect(decisionPanel(consultant).locator("legend", { hasText: "Premises (optional)" })).toHaveCount(0);
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees to the pilot ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer private reason ${unique}`);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();

    // Reviewing a claim no premise reaches changes S-02 only.
    await review(fixture, claims.u, claims.text.uCondition, `Lunch moves are tentative ${unique}`);
    for (const page of fixture.pages) {
      await goToArea(page, "evidence");
      await expect(page.locator(`#${recordAnchor("claim", claims.u)} > p`).first()).toHaveText("Uncertainty · Claim · Contributor: tracer_owner");
      await goToArea(page, "decision");
      const read = await freshAgreement(page);
      expect(read.topic_version).toBe(t);
      expect(read.decision?.premise_review).toBeUndefined();
      await expect(premiseStatus(page)).toHaveCount(0);
      await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();
    }

    // Reviewing Q, on which the premise P depends, advances the topic once in the same commit.
    await probe(consultant);
    await review(fixture, claims.q, claims.text.qCondition, `Two folders had no notes ${unique}`);
    const changedAt = t + 1;
    await expectTopicVersion(decisionPanel(owner), changedAt);
    for (const page of [observer, consultant]) await expectTopicVersionOf(decisionPanel(page), decisionPanel(owner));
    const changed = `Premise changed — review needed: “${claims.text.q}”, on which decision premise “${claims.text.p}” depends, changed from Conditional assumption to Uncertainty at Topic v${changedAt}.`;
    for (const page of fixture.pages) {
      await expect(premiseStatus(page)).toHaveText(statusNeeded(1, changedAt));
      const changes = decisionPanel(page).locator("#decision-premise-changes > li");
      await expect(changes).toHaveCount(1);
      await expect(changes).toContainText(changed);
      await expect(changes.locator("p")).toHaveText(`Chain: “${claims.text.p}” → “${claims.text.q}”`);
      await expect(feedbackMessage(decisionPanel(page)).getByText(changed, { exact: true })).toBeVisible();
      await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toHaveCount(0);
    }
    for (const page of [observer, consultant]) {
      await goToArea(page, "overview");
      await expect.poll(async () => (await attentionText(page)).split("\n")).toContain(attentionReason);
      await goToArea(page, "decision");
    }
    await expect.poll(async () => (await kinds(consultant)).includes("topic")).toBe(true);
    // The topic change is content-free: it names only this topic.
    for (const entry of (await events(consultant)).filter(frame => frame.notification.kind === "topic")) {
      expect(Object.keys(entry.notification).sort()).toEqual(notificationKeys);
      expect(entry.notification.topic_id).toBe(fixture.topic);
    }

    // The agreement reads, with and without candidates, carry no identifier but the topic and its claims
    // (the fixture's own unique marker inside seeded texts is not an identifier of the read).
    const allowed = new Set([fixture.topic, claims.p, claims.q, claims.u]);
    for (const page of [owner, consultant]) {
      const read = await freshAgreement(page);
      expect(read.decision?.premise_review?.review_needed).toBe(true);
      expect(read.decision?.premise_review?.changes.map(change => change.path)).toEqual([[claims.text.p, claims.text.q]]);
      for (const id of JSON.stringify(read).split(unique).join("").match(uuids) ?? []) expect(allowed.has(id.toLowerCase()), id).toBe(true);
    }

    // Both related members check their understanding and agree again; the change reads as reviewed.
    for (const page of [owner, observer]) await goToArea(page, "understanding");
    await checkUnderstanding(owner, question, `Owner understands the reviewed premise ${unique}`, `Owner rechecked the premise ${unique}`);
    await checkUnderstanding(observer, question, `Observer understands the reviewed premise ${unique}`, `Observer rechecked the premise ${unique}`);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees again ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer agrees again ${unique}`);
    for (const page of fixture.pages) {
      await expect(premiseStatus(page)).toHaveText(statusReviewed(1, changedAt));
      await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();
    }
    // The overview's next step and attention list no longer name the premise change, once the attention read is applied.
    for (const page of fixture.pages) {
      const list = await openTopicAttention<{ items: { reason: string }[] }>(page, fixture.topic);
      expect(list.items.map(item => `Reason: ${item.reason}`)).not.toContain(attentionReason);
      await expect.poll(() => attentionText(page)).not.toContain("Loading attention items…");
      await expect.poll(async () => (await attentionText(page)).split("\n")).not.toContain(attentionReason);
    }
  } finally {
    await fixture.close();
  }
});

test("a revised Topic members material cited in the premise chain shows the premise change under the current official content", async ({ browser }) => {
  test.setTimeout(240_000);
  let fence = "";
  const fixture = await setup(browser, "official", (directory, topic, unique) => { fence = register(directory, topic, `Fence ${unique}`).target_id; });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { claims, unique } = fixture;
    await align(fixture);
    const wording = `Adopt a written-decision pilot ${unique}`;
    const { topicVersion: t } = await propose(fixture, wording, [claims.text.p]);
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees to the pilot ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer private reason ${unique}`);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn(1), { exact: true })).toBeVisible();
    await officialize(fixture, t);

    // Revising the material Q cites records the material cause and then the premise cause: the topic advances twice.
    const reason = `The pilot log gained a second week ${unique}`;
    workbench(fixture.directory, fixture.topic, handles[0], { ReviseMaterial: { material_id: claims.material, version: 1, filename: "pilot-log.md", body: `# ${claims.text.material} v2`, reason } });
    const changedAt = t + 2;
    await expectTopicVersion(decisionPanel(owner), changedAt);
    for (const page of [observer, consultant]) await expectTopicVersionOf(decisionPanel(page), decisionPanel(owner));
    const materialReason = `No longer current: “${claims.text.material}” changed from v1 to v2 at Topic v${t + 1}. Reason: ${reason}.`;
    const premiseChange = `Premise changed — review needed: “${claims.text.material}” changed from v1 to v2 at Topic v${changedAt}; it is cited by “${claims.text.q}”, on which decision premise “${claims.text.p}” depends.`;
    for (const page of fixture.pages) {
      await expect(feedbackMessage(decisionPanel(page)).locator("li")).toHaveText([materialReason, premiseChange]);
      await expect(premiseStatus(page)).toHaveText(statusNeeded(1, changedAt));
    }

    // Every member's official view keeps the official content and lists both causes under the reconsideration they opened.
    for (const page of fixture.pages) {
      const read = await openOfficialView<OfficialContentRead>(page);
      expect(read.value.current?.wording).toBe(wording);
      const official = officialContent(page);
      await expect(official.getByRole("heading", { name: "Official version 1 (under reconsideration)", exact: true })).toBeVisible();
      await expect(official.getByText(wording, { exact: true })).toBeVisible();
      await expect(official.locator("#official-premises > li")).toHaveText([`${conditional}: “${claims.text.p}”`]);
      await expect(official.locator("#official-reconsideration")).toHaveText(reconsiderationOpen(t, changedAt));
      await expect(official.locator("#official-reconsideration-1 li[data-opened]")).toHaveText([opened(t + 1, materialReason), opened(changedAt, premiseChange)]);
    }

    // A material outside the chain advances the topic once and joins the open reconsideration with no premise change.
    workbench(fixture.directory, fixture.topic, handles[0], { ReviseMaterial: { material_id: fence, version: 1, filename: "fence.md", body: `# Fence revised ${unique}`, reason: `The fence changed ${unique}` } });
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-reconsideration")).toHaveText(reconsiderationOpen(t, changedAt));
      await expect(official.locator("#official-reconsideration-1 li[data-opened]")).toHaveText([
        opened(t + 1, materialReason), opened(changedAt, premiseChange),
        `Added while open — Topic v${changedAt + 1}: No longer current: “Fence ${unique}” changed from v1 to v2 at Topic v${changedAt + 1}. Reason: The fence changed ${unique}.`,
      ]);
      await expect(official.locator("ol#official-reconsiderations > li")).toHaveCount(1);
      await expect(premiseStatus(page)).toHaveText(statusNeeded(1, changedAt));
    }
  } finally {
    await fixture.close();
  }
});

test("a revision replaces the premise set; former premises, citation-only reviews and Only-me revisions do not advance the topic; a foreign premise is refused", async ({ browser }) => {
  test.setTimeout(240_000);
  let privateNotes = "";
  const fixture = await setup(browser, "revision", (directory, topic, unique) => {
    privateNotes = workbench(directory, topic, handles[1], { RegisterMaterial: { filename: "private-notes.md", title: `Private notes ${unique}`, body: `# Private notes ${unique}`, audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
  });
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { claims, unique } = fixture;
    const wording = `Adopt a written-decision pilot ${unique}`;
    const { topicVersion: t } = await propose(fixture, wording, [claims.text.p]);

    // The revision form pre-checks the current premise; the new set is sent whole. Its acknowledgement is lost.
    const revise = await form(decisionPanel(owner), "Revise wording");
    await expect(premiseBox(revise, conditional, claims.text.p)).toBeChecked();
    await expect(premiseBox(revise, conditional, claims.text.u)).not.toBeChecked();
    await premiseBox(revise, conditional, claims.text.p).uncheck();
    await premiseBox(revise, conditional, claims.text.u).check();
    const reason = `Lunch timing decides the pilot ${unique}`;
    await revise.getByLabel("Reason for revision", { exact: true }).fill(reason);
    const lost = await loseAgreementAcknowledgement(owner, revise, "Revise wording");
    const body = JSON.parse(lost.body) as AgreementBody;
    expect(body.request.action.ReviseDecision).toMatchObject({ wording, wording_version: 1, premises: [claims.u] });

    // The committed revision arrives live and an explicit reload follows; the form keeps the exact unconfirmed request.
    for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${t}`, exact: true })).toBeVisible();
    await freshAgreement(owner);
    await expect(revise.getByRole("alert")).toContainText("Outcome unknown:");
    await expect(premiseBox(revise, conditional, claims.text.u)).toBeChecked();
    await expect(premiseBox(revise, conditional, claims.text.p)).not.toBeChecked();
    await expect(revise.getByLabel("Reason for revision", { exact: true })).toHaveValue(reason);
    const retried = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
    const recovered = await submitTo(owner, revise, "Revise wording", "agreement");
    const revision = await retried;
    expect(revision.postData()).toBe(lost.body);
    expect(recovered.target_id).toBe(lost.result.target_id);
    const recorded = await freshAgreement(owner);
    expect(recorded.decision?.wording_version).toBe(2);
    expect(recorded.decision?.earlier_versions).toHaveLength(1);
    for (const page of fixture.pages) {
      await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v2 · Topic v${t}`, exact: true })).toBeVisible();
      const premises = decisionPanel(page).locator("#decision-premises > li");
      await expect(premises).toHaveCount(1);
      await expect(premises).toContainText(`${conditional}: “${claims.text.u}” Condition: ${claims.text.uCondition}`);
      const earlier = disclosure(decisionPanel(page), "Earlier wording versions");
      await summaryOf(earlier).click();
      await expect(earlier.getByRole("article").getByText(`Premises: “${claims.text.p}”`, { exact: true })).toBeVisible();
    }

    // Q no longer reaches any target wording: its review changes S-02 only.
    await review(fixture, claims.q, claims.text.qCondition, `Two folders had no notes ${unique}`);
    for (const page of fixture.pages) {
      await goToArea(page, "evidence");
      await expect(page.locator(`#${recordAnchor("claim", claims.q)} > p`).first()).toHaveText("Uncertainty · Claim · Contributor: tracer_owner");
      await goToArea(page, "decision");
      expect((await freshAgreement(page)).topic_version).toBe(t);
      await expect(premiseStatus(page)).toHaveCount(0);
    }

    // A review of the premise U that only adds a citation does not advance the topic.
    workbench(fixture.directory, fixture.topic, handles[1], {
      ReviewClaim: { claim_id: claims.u, version: await claimVersion(fixture, claims.u), condition: claims.text.uCondition, state: conditional, evidence: [{ material_id: privateNotes, version: 1 }], result: `Private notes back the noon slot ${unique}` },
    });
    await goToArea(observer, "evidence");
    await expect(observer.locator(`#${recordAnchor("claim", claims.u)}`).getByRole("link", { name: `Private notes ${unique} v1`, exact: true })).toBeVisible();
    for (const page of fixture.pages) {
      await goToArea(page, "decision");
      const read = await freshAgreement(page);
      expect(read.topic_version).toBe(t);
      expect(read.decision?.premise_review).toBeUndefined();
    }

    // Revising the observer's Only-me material that U cites shows only the observer's private line.
    workbench(fixture.directory, fixture.topic, handles[1], { ReviseMaterial: { material_id: privateNotes, version: 1, filename: "private-notes.md", body: `# Private notes v2 ${unique}`, reason: `Private correction ${unique}` } });
    await goToArea(observer, "evidence");
    await expect(observer.locator(`#${recordAnchor("claim", claims.u)}`).getByText("Cited material revised: v1 → v2 (your Only-me material) — review needed", { exact: true })).toBeVisible();
    for (const page of [owner, consultant]) {
      const read = await freshAgreement(page);
      expect(read.topic_version).toBe(t);
      expect(read.decision?.premise_review).toBeUndefined();
      await expect(decisionPanel(page)).not.toContainText("Premise changed");
    }

    // The same revision replayed with an id that is not this topic's claim is refused at the current versions, with no write.
    const current = await freshAgreement(owner);
    const forged = {
      request: {
        ...body.request, command_id: randomUUID(),
        action: { ReviseDecision: { ...body.request.action.ReviseDecision, topic_version: current.topic_version, wording_version: current.decision!.wording_version, premises: [randomUUID()] } },
      },
    };
    const refused = await replay(owner, revision, forged);
    expect(refused.ok).toBe(false);
    expect(refusalCode(refused.text)).toEqual("PremiseNotInTopic");
    const after = await freshAgreement(owner);
    expect(after.topic_version).toBe(current.topic_version);
    expect(after.decision?.wording_version).toBe(2);
    expect(after.decision?.premises?.map(premise => premise.claim_id)).toEqual([claims.u]);
  } finally {
    await fixture.close();
  }
});

/** Seeds an owner and observer who are related and a consultant who is only a member, plus the premise claims; `prepare` runs CLI commands before anyone signs in. */
async function setup(browser: Browser, label: string, prepare: (directory: string, topic: string, unique: string) => void): Promise<Fixture> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-premise-links-${label}-`));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `premise-links-${label}-${unique}`, {
      owner: handles[0], title: `Premise links ${label} ${unique}`, purpose: "Decide on a written-decision pilot", members: [handles[1], handles[2]],
      related: [{ handle: handles[0], reason: `Owns the pilot decision ${unique}` }, { handle: handles[1], reason: `Reviews team notes ${unique}` }],
    });
    const claims = seedPremiseClaims(directory, topic, unique);
    prepare(directory, topic, unique);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    const requests: Request[] = [];
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      // Capture the real workbench read request rather than guessing its URL and encoding.
      const loaded = page.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
      await openDecision(page, topic);
      requests.push((await loaded).request());
    }
    return {
      directory, unique, topic, claims, pages, workbenchRequest: requests[0],
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Adds one key question and checks both related members' understanding at the current topic version; returns the question. */
async function align(fixture: Fixture): Promise<string> {
  const [owner, observer] = fixture.pages;
  const { unique } = fixture;
  const question = `Which decisions does the pilot cover ${unique}?`;
  for (const page of fixture.pages) await goToArea(page, "understanding");
  const add = await form(understanding(owner), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(question);
  await submitTo(owner, add, "Add key question", "understanding");
  for (const page of fixture.pages) await expect(keyQuestions(understanding(page)).getByText(question, { exact: true })).toBeVisible();
  for (const page of fixture.pages.slice(1)) await expectTopicVersionOf(understanding(page), understanding(owner));
  const version = await topicVersion(owner);
  for (const page of fixture.pages) {
    await goToArea(page, "decision");
    await expectTopicVersion(decisionPanel(page), version);
  }
  for (const page of [owner, observer]) await goToArea(page, "understanding");
  await checkUnderstanding(owner, question, `Owner understands the pilot ${unique}`, `Owner checked the pilot ${unique}`);
  await checkUnderstanding(observer, question, `Observer understands the pilot ${unique}`, `Observer checked the pilot ${unique}`);
  for (const page of [owner, observer]) await goToArea(page, "decision");
  return question;
}

/** The owner proposes `wording` linking the claims with these texts; returns the sent action and the topic version every member then shows. */
async function propose(fixture: Fixture, wording: string, premises: string[]): Promise<{ action: DecisionAction; topicVersion: number }> {
  const owner = fixture.pages[0];
  const proposal = await form(decisionPanel(owner), "Propose decision wording");
  await proposal.getByLabel("Decision wording", { exact: true }).fill(wording);
  // Check in reverse order: the request follows the claims' recorded order, not the clicks.
  for (const claim of [...premises].reverse()) await premiseBox(proposal, conditional, claim).check();
  const sent = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_agreement"));
  await submitTo(owner, proposal, "Propose decision wording", "agreement");
  const action = ((await sent).postDataJSON() as AgreementBody).request.action.ProposeDecision!;
  const topicVersion = await shownTopicVersion(decisionPanel(owner));
  for (const page of fixture.pages) await expect(decisionPanel(page).getByRole("heading", { name: `Decision wording v1 · Topic v${topicVersion}`, exact: true })).toBeVisible();
  return { action, topicVersion };
}

/** The observer officializes the agreed wording from the preview; every member's S-08 then states official version 1. */
async function officialize(fixture: Fixture, topicVersion: number) {
  const observer = fixture.pages[1];
  const opener = decisionPanel(observer).getByRole("button", { name: "Preview official content", exact: true });
  await expectActionAllowed(opener);
  await opener.click();
  const preview = decisionPanel(observer).getByRole("region", { name: "Official content preview", exact: true });
  await expect(preview).toBeFocused();
  const [response] = await Promise.all([
    observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("officialize_decision")),
    preview.getByRole("button", { name: "Officialize decision", exact: true }).click(),
  ]);
  expect(response.ok(), await response.text()).toBe(true);
  for (const page of fixture.pages) {
    await expect(page.locator("#decision-official-status")).toHaveText(`Official version 1 records decision wording v1 at Topic v${topicVersion}. Read it in the Official view of the topic workbench.`);
  }
}

/** The claim's current version from a fresh authorized workbench read, as the CLI review must name it. */
async function claimVersion(fixture: Fixture, claim: string): Promise<number> {
  const read = await replay(fixture.pages[0], fixture.workbenchRequest, fixture.workbenchRequest.postDataJSON());
  expect(read.ok, read.text).toBe(true);
  const body = JSON.parse(read.text);
  expect(body.status).toBe("ready");
  return (body.value.claims as { claim_id: string; version: number }[]).find(entry => entry.claim_id === claim)!.version;
}

/** As the topic owner, reviews `claim` from Conditional assumption to Uncertainty with its condition unchanged, naming its current version. */
async function review(fixture: Fixture, claim: string, condition: string, result: string) {
  const version = await claimVersion(fixture, claim);
  workbench(fixture.directory, fixture.topic, handles[0], { ReviewClaim: { claim_id: claim, version, condition, state: "Uncertainty", evidence: [], result } });
}

/** Reads S-08 again (the header's `Read again`) and returns the agreement read it applied. */
function freshAgreement(page: Page): Promise<AgreementRead> {
  return readAgainReflected<AgreementRead>(page, decisionPanel(page), "read_topic_agreement_reflected");
}
