import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser } from "@playwright/test";
import {
  agreeOnWording, attentionRead, attentionReasons, checkUnderstanding, cliLive, closedByOfficial, confirmNoChange, decisionPanel, disclosure, escape,
  expectTopicVersionOf, fillNoChange, form, goToArea, impactChange, impactReview, kinds, officialContent, officialize, opened, openHeading, openImpactReview, openOfficialView,
  openPreview, openTopicAttention, probe, reconsiderationPanel, reconsiderationRecord, reloadReflected, reofficializedLine, replay, routes, setupDecisionTopic, stateDecision, statusLine, submitTo,
  understanding, uuids, workbench,
} from "./support";
import type { AgreedWording, DecisionFixture } from "./support";

const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"] as const;
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!process.env.IDEAPOT_CLI || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type AttentionList = { items: { reason: string }[] };
type ReconsiderationRead = {
  reconsideration: number; official_version: number; agreed_topic_version: number; opened_topic_version: number; status: "open" | "no_change_needed" | "reofficialized";
  closed_topic_version: number | null; reofficialized_as: number | null; confirmed: number; required: number; too_few: boolean;
};
type OfficialContentRead = { current: ({ official_version: number; closed_reconsideration?: number } & Record<string, unknown>) | null; reconsiderations?: ReconsiderationRead[] } & Record<string, unknown>;
type AgreementRead = { reconsideration?: ReconsiderationRead } & Record<string, unknown>;
type ImpactReviewRead = { changes: unknown[] } & Record<string, unknown>;
type Official = DecisionFixture & { material: string; title: string; flow: AgreedWording; a: number };

// Exact S-08, S-02, S-09 and attention strings (crates/web/src/{reconsideration,agreement,official,impact}.rs,
// crates/application/src/services/attention/items.rs).
const attentionReason = "Official version 1 is under reconsideration after a recorded change.";
const statementReason = (topic: number) => `The topic changed after your decision statement at Topic v${topic}.`;
const pastAgreement = (a: number, r: number, t: number) =>
  `This is the past agreement, recorded at Topic v${a}. Reconsideration ${r} opened at Topic v${t} after a recorded change; the official content stays recorded and is not deleted. A new agreement becomes official only when every related member agrees again and it is officialized.`;
const notCurrent = (n: number, a: number) =>
  `Official version ${n} is no longer the current agreement: the topic changed after Topic v${a} without a change that opens reconsideration. It stays the official content.`;
const tally = (k: number, m: number, now: number) => `${k} of ${m} related members confirmed at Topic v${now} that no change is needed.`;
const onlyRelated = "Only related members can confirm that no change is needed.";
const notOpen = "There is no open reconsideration to confirm.";
const closedStatus = (r: number) => `No change needed recorded. Reconsideration ${r} is closed: every related member confirmed that no change is needed.`;
const closedNoChange = (r: number, c: number) => `Reconsideration ${r} closed at Topic v${c}: every related member confirmed that no change is needed.`;
const closesOnOfficialize = (r: number, n: number) => `Officializing closes reconsideration ${r}. Official version ${n} then stays as a past official version.`;
const newAgreement = (t: number, r: number, p: number) => `New agreement: officialized at Topic v${t} after reconsideration ${r} of official version ${p}.`;
const reconsidered = (r: number, m: number, t: number) => `Reconsidered after a recorded change (reconsideration ${r}); replaced by official version ${m} at Topic v${t}.`;
const openLine = (r: number, n: number, t: number) => `Reconsideration ${r} of official version ${n} — open since Topic v${t}`;
const noChangeLine = (r: number, n: number, c: number) => `Reconsideration ${r} of official version ${n} — closed at Topic v${c}: no change needed`;
const added = (x: number, text: string) => `Added while open — Topic v${x}: ${text}`;
const revisedCause = (title: string, from: number, x: number, why: string) => `No longer current: “${title}” changed from v${from} to v${from + 1} at Topic v${x}. Reason: ${why}.`;
const consensusOn = "Consensus — all 2 related members agree to wording v1.";
const recoveryReason = "Outcome unknown: your confirmation may or may not have been recorded. Confirm no change needed again to confirm; the same request is reused.";
const requestKeys = ["command_id", "reason", "reconsideration", "topic_id", "topic_version"];
const resultKeys = ["closed", "cursor", "reconsideration"];

test("a recorded material revision opens reconsideration in its own commit for every member, a later cause joins it, and officializing again separates the past and the new agreement", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await officialFixture(browser, "reofficialize");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { topic, unique, a, title, flow } = fixture;
    for (const page of fixture.pages) await openOfficialView(page);
    await probe(consultant);

    // The attention list is read only on the overview: each member's second tab stays on it, its fresh-load read consumed before the
    // revision, while the first tabs keep the decision area mounted to show the change live.
    const overviews = await Promise.all(fixture.pages.map(page => page.context().newPage()));
    for (const tab of overviews) await openTopicAttention<AttentionList>(tab, topic);
    // The revision commits the cause and opens reconsideration 1 in the same batch; every screen shows it without a reload.
    const items = [overviews[0], overviews[1]].map(page => attentionRead<AttentionList>(page, topic, list => attentionReasons(list).includes(attentionReason)));
    const bystander = attentionRead<AttentionList>(overviews[2], topic, () => true);
    const first = `Log corrected ${unique}`;
    revise(fixture, 1, first);
    await topicAt(fixture, a + 1);
    const firstCause = revisedCause(title, 1, a + 1, first);
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)", cliLive);
      await expect(official.locator("#official-reconsideration")).toHaveText(pastAgreement(a, 1, a + 1));
      await expect(official.locator("ol#official-reconsiderations > li")).toHaveCount(1);
      const record = reconsiderationRecord(official, "official", 1);
      await expect(record).toHaveAttribute("data-reconsideration-state", "open");
      await expect(record).toContainText(openLine(1, 1, a + 1));
      await expect(record.locator("li[data-opened]")).toHaveText([opened(a + 1, firstCause)]);
      await expect(record.locator('li[data-opened="true"]')).toHaveCount(1);
      // The official v1 wording, conditions and uncertainty stay as recorded.
      await expect(official.getByText(`Decision wording v1 · Topic v${a}`, { exact: true })).toBeVisible();
      for (const text of [flow.wording, flow.conditions, flow.uncertainty]) await expect(official.getByText(text, { exact: true })).toBeVisible();
      await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1));
      await expect(reconsiderationPanel(page).locator("#decision-reconsideration-causes > li")).toHaveText([opened(a + 1, firstCause)]);
    }
    await expect.poll(async () => {
      const seen = await kinds(consultant);
      return seen.includes("agreement") && seen.includes("topic");
    }, cliLive).toBe(true);
    // Only the two related members get the attention item (the consultant's official view shows the reconsideration above).
    for (const item of items) expect(attentionReasons((await item).list).filter(reason => reason === attentionReason)).toHaveLength(1);
    expect(attentionReasons((await bystander).list)).not.toContain(attentionReason);

    // A second recorded change joins the open reconsideration as a cause; no second reconsideration opens.
    const second = `Log extended ${unique}`;
    revise(fixture, 2, second);
    await topicAt(fixture, a + 2);
    const secondCause = revisedCause(title, 2, a + 2, second);
    for (const page of fixture.pages) {
      const official = officialContent(page);
      const record = reconsiderationRecord(official, "official", 1);
      await expect(record.locator("li[data-opened]")).toHaveText([opened(a + 1, firstCause), added(a + 2, secondCause)], cliLive);
      await expect(record.locator('li[data-opened="false"]')).toHaveCount(1);
      await expect(official.locator("ol#official-reconsiderations > li")).toHaveCount(1);
      await expect(reconsiderationPanel(page).locator("#decision-reconsideration-causes > li")).toHaveText([opened(a + 1, firstCause), added(a + 2, secondCause)]);
    }

    // Both related members align (understanding area) and agree again (decision area) at the current topic version; the preview says
    // officializing closes it.
    for (const page of [owner, observer]) {
      await goToArea(page, "understanding");
      await expect(understanding(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${a + 2} ·`);
    }
    await checkUnderstanding(owner, flow.question, `Owner understands the corrected log ${unique}`, `Owner rechecked the corrected log ${unique}`);
    await checkUnderstanding(observer, flow.question, `Observer understands the corrected log ${unique}`, `Observer rechecked the corrected log ${unique}`);
    for (const page of [owner, observer]) await goToArea(page, "decision");
    await stateDecision(owner, "Agree", "RelatedMembers", `Owner agrees again ${unique}`);
    await stateDecision(observer, "Agree", "Holder", `Observer agrees again ${unique}`);
    for (const page of fixture.pages) await expect(decisionPanel(page).getByText(consensusOn, { exact: true })).toBeVisible();
    await openPreview(owner);
    await expect(decisionPanel(owner).locator("#officialize-closes-reconsideration")).toHaveText(closesOnOfficialize(1, 1));
    const cleared = [overviews[0], overviews[1]].map(page => attentionRead<AttentionList>(page, topic, list => !attentionReasons(list).includes(attentionReason)));
    const again = await officialize(owner);
    expect(again.response.ok(), await again.response.text()).toBe(true);
    expect((await again.response.json()).official_version).toBe(2);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(2, a + 2));

    // Official version 2 is the new agreement; official version 1 stays as the past agreement; reconsideration 1 is closed by it.
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-current-heading")).toHaveText("Official version 2 (current)", cliLive);
      await expect(official.locator("#official-new-agreement")).toHaveText(newAgreement(a + 2, 1, 1));
      const past = official.locator("#official-past-versions > li#official-version-1");
      await expect(past).toContainText(`Official version 1 · Decision wording v1 · Topic v${a} — replaced by official version 2`);
      await expect(past).toContainText(reconsidered(1, 2, a + 2));
      await expect(past.getByText(flow.wording, { exact: true })).toBeVisible();
      const record = reconsiderationRecord(official, "official", 1);
      await expect(record).toHaveAttribute("data-reconsideration-state", "reofficialized");
      await expect(record).toContainText(reofficializedLine(1, 1, 2, a + 2));
      await expect(official.locator("#official-reconsideration")).toHaveCount(0);
      await expect(official.locator("#official-not-current")).toHaveCount(0);
      await expect(decisionPanel(page).locator("#decision-reconsideration-closed")).toHaveText(closedByOfficial(1, 2));
      await expect(reconsiderationPanel(page)).toHaveCount(0);
    }
    for (const item of cleared) expect(attentionReasons((await item).list)).not.toContain(attentionReason);

    // The reads carry no identifier but the topic's.
    const read = await reloadReflected<OfficialContentRead>(consultant, officialContent(consultant), "Reload official content", "read_official_content_reflected");
    expect(read.current).toMatchObject({ official_version: 2, closed_reconsideration: 1 });
    expect(read.reconsiderations).toEqual([expect.objectContaining({ reconsideration: 1, official_version: 1, agreed_topic_version: a, opened_topic_version: a + 1, status: "reofficialized", closed_topic_version: a + 2, reofficialized_as: 2 })]);
    const agreement = await reloadReflected<AgreementRead>(consultant, decisionPanel(consultant), "Reload decision", "read_topic_agreement_reflected");
    expect(agreement.reconsideration).toMatchObject({ reconsideration: 1, status: "reofficialized" });
    // The official read carries no identifier; the decision read only the topic's and its visible material's.
    onlyIds(JSON.stringify(read), unique, []);
    onlyIds(JSON.stringify(agreement), unique, [topic, fixture.material]);
  } finally { await fixture.close(); }
});

test("a change without a recorded cause only marks the official version not current, and every related member's no-change confirmation closes the next reconsideration", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await officialFixture(browser, "no-change");
  try {
    const [owner, observer, consultant] = fixture.pages;
    const { directory, topic, unique, a, material } = fixture;
    for (const page of fixture.pages) await openOfficialView(page);

    // A second key question advances the topic without a recorded cause: no reconsideration, only the not-current line. The owner's
    // attention list is read on a second tab that stays on the overview, its fresh-load read consumed before the change.
    const ownerOverview = await owner.context().newPage();
    await openTopicAttention<AttentionList>(ownerOverview, topic);
    const ownerAttention = attentionRead<AttentionList>(ownerOverview, topic, list => attentionReasons(list).includes(statementReason(a)));
    await goToArea(owner, "understanding");
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(`Who reads the pilot log ${unique}?`);
    await submitTo(owner, add, "Add key question", "understanding");
    await goToArea(owner, "decision");
    await topicAt(fixture, a + 1);
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-not-current")).toHaveText(notCurrent(1, a), cliLive);
      await expect(decisionPanel(page).locator("#decision-official-not-current")).toHaveText(notCurrent(1, a));
      await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
      await expect(official.locator("#official-reconsideration")).toHaveCount(0);
      await expect(official.locator("ol#official-reconsiderations")).toHaveCount(0);
      await expect(reconsiderationPanel(page)).toHaveCount(0);
    }
    // The owner's statement no longer counts (positive), but no reconsideration item appears.
    expect(attentionReasons((await ownerAttention).list)).not.toContain(attentionReason);

    // A reported access loss is a recorded cause: reconsideration 1 opens.
    workbench(directory, topic, handles[0], { ReportMaterialAccessLost: { material_id: material, reason: `The original log location is gone ${unique}` } });
    const now = a + 2;
    await topicAt(fixture, now);
    for (const page of fixture.pages) {
      await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), cliLive);
      await expect(officialContent(page).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
      await expect(officialContent(page).locator("#official-not-current")).toHaveCount(0);
    }

    // The owner confirms that no change is needed: one of two, the reconsideration stays open.
    const ownerReason = `The log is mirrored elsewhere ${unique}`;
    const first = await confirmNoChange(owner, ownerReason);
    expect(Object.keys(first.payload.request).sort()).toEqual(requestKeys);
    expect(first.payload.request).toMatchObject({ topic_id: topic, reconsideration: 1, topic_version: now, reason: ownerReason });
    expect(first.payload.request.command_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(Object.keys(first.result).sort()).toEqual(resultKeys);
    expect(first.result).toMatchObject({ reconsideration: 1, closed: false });
    for (const page of fixture.pages) await expect(reconsiderationPanel(page).locator("#decision-no-change-tally")).toHaveText(tally(1, 2, now), cliLive);
    await expect(reconsiderationPanel(owner).getByText(`You confirmed at Topic v${now} that no change is needed.`, { exact: true })).toBeVisible();

    // The member who is not related is offered no form, and the server refuses the same request from them.
    await expect(reconsiderationPanel(consultant).getByText(onlyRelated, { exact: true })).toBeVisible();
    await expect(disclosure(reconsiderationPanel(consultant), "Confirm no change needed")).toHaveCount(0);
    const unrelated = await replay(consultant, first.request, { request: { ...first.payload.request, command_id: randomUUID() } });
    expect(unrelated.ok).toBe(false);
    expect(unrelated.text).toContain(onlyRelated);
    await expect(reconsiderationPanel(consultant).locator("#decision-no-change-tally")).toHaveText(tally(1, 2, now));

    // The observer's closing confirmation commits but its response is lost. The retained recovery outside the section survives
    // the live refresh that removes the closed section and an explicit reload, and resends the exact request.
    const observerReason = `The mirror is kept current ${unique}`;
    let lost: { body: string; ok: boolean; text: string } | undefined;
    await observer.route("**/*confirm_no_change_needed*", async route => {
      const response = await route.fetch();
      lost = { body: route.request().postData()!, ok: response.ok(), text: await response.text() };
      await route.abort("failed");
    }, { times: 1 });
    const confirm = await fillNoChange(observer, observerReason);
    await confirm.getByRole("button", { name: "Confirm no change needed", exact: true }).click();
    const unknown = decisionPanel(observer).locator("#no-change-recovery-reason");
    await expect(unknown).toHaveText(recoveryReason);
    await expect(unknown).toHaveAttribute("role", "alert");
    expect(lost).toBeDefined();
    expect(lost!.ok, lost!.text).toBe(true);
    const lostRequest = JSON.parse(lost!.body).request as typeof first.payload.request;
    expect(lostRequest).toMatchObject({ topic_id: topic, reconsideration: 1, topic_version: now, reason: observerReason });
    expect(lostRequest.command_id).not.toBe(first.payload.request.command_id);
    expect(JSON.parse(lost!.text)).toMatchObject({ reconsideration: 1, closed: true });
    for (const page of fixture.pages) await expect(officialContent(page).locator("#official-current-heading")).toHaveText("Official version 1 (current)", cliLive);
    await expect(reconsiderationPanel(observer)).toHaveCount(0);
    await reloadReflected<AgreementRead>(observer, decisionPanel(observer), "Reload decision", "read_topic_agreement_reflected");
    const recovery = decisionPanel(observer).getByRole("button", { name: "Confirm no change needed again to confirm", exact: true });
    await expect(recovery).toHaveAttribute("id", "no-change-recovery");
    await expect(unknown).toHaveText(recoveryReason);
    await expect(recovery).toBeEnabled();
    const [receipt] = await Promise.all([
      observer.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("confirm_no_change_needed")),
      recovery.click(),
    ]);
    expect(receipt.ok(), await receipt.text()).toBe(true);
    expect(receipt.request().postData()).toBe(lost!.body);
    const replayed = await receipt.json();
    expect(Object.keys(replayed).sort()).toEqual(resultKeys);
    expect(replayed).toMatchObject({ reconsideration: 1, closed: true });
    const status = decisionPanel(observer).locator("#no-change-status");
    await expect(status).toHaveText(closedStatus(1));
    await expect(status).toBeFocused();
    await expect(recovery).toHaveCount(0);
    await expect(unknown).toHaveCount(0);

    // Every screen shows official version 1 current again with both confirmations and their reasons.
    const confirmed = (handle: string, reason: string) => new RegExp(`^${escape(`${handle}: ${reason} · Topic v${now} · `)}.+ UTC$`);
    for (const page of fixture.pages) {
      const official = officialContent(page);
      await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
      await expect(official.locator("#official-no-change")).toHaveText(closedNoChange(1, now));
      await expect(official.locator("#official-not-current")).toHaveCount(0);
      await expect(official.locator("#official-reconsideration")).toHaveCount(0);
      const record = reconsiderationRecord(official, "official", 1);
      await expect(record).toHaveAttribute("data-reconsideration-state", "no_change_needed");
      await expect(record).toContainText(noChangeLine(1, 1, now));
      await expect(record.locator("ul > li")).toHaveCount(2);
      await expect(decisionPanel(page).locator("#decision-reconsideration-closed")).toHaveText(closedNoChange(1, now));
    }
    // Each reason is read on the screens of the members who did not type it.
    for (const page of [observer, consultant]) {
      await expect(reconsiderationRecord(officialContent(page), "official", 1).locator("ul > li").filter({ hasText: `${handles[0]}: ` })).toHaveText(confirmed(handles[0], ownerReason));
    }
    for (const page of [owner, consultant]) {
      await expect(reconsiderationRecord(officialContent(page), "official", 1).locator("ul > li").filter({ hasText: `${handles[1]}: ` })).toHaveText(confirmed(handles[1], observerReason));
    }

    // With nothing open, the owner's retained request under a new command is refused.
    const late = await replay(owner, first.request, { request: { ...first.payload.request, command_id: randomUUID() } });
    expect(late.ok).toBe(false);
    expect(late.text).toContain(notOpen);
  } finally { await fixture.close(); }
});

test("a recorded change in one topic leaves another topic's official content as it was, and a later change makes an earlier confirmation not count", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await officialFixture(browser, "isolation-a");
  let other: Official | undefined;
  try {
    other = await officialFixture(browser, "isolation-b");
    const [owner, observer, consultant] = fixture.pages;
    const { unique, a, title } = fixture;
    for (const page of [...fixture.pages, ...other.pages]) await openOfficialView(page);
    const unchanged = async (topic: Official) => {
      for (const page of topic.pages) {
        const official = officialContent(page);
        await expect(official.locator("#official-current-heading")).toHaveText("Official version 1 (current)");
        await expect(official.locator("ol#official-reconsiderations")).toHaveCount(0);
        await expect(official.locator("#official-reconsideration")).toHaveCount(0);
        await expect(official.locator("#official-not-current")).toHaveCount(0);
        await expect(reconsiderationPanel(page)).toHaveCount(0);
        await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, topic.a));
        await expect(decisionPanel(page).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${topic.a} ·`);
      }
      const read = await reloadReflected<OfficialContentRead>(topic.pages[2], officialContent(topic.pages[2]), "Reload official content", "read_official_content_reflected");
      expect(Object.keys(read)).not.toContain("agreement");
      expect(Object.keys(read)).not.toContain("reconsiderations");
      expect(Object.keys(read.current!)).not.toContain("closed_reconsideration");
    };

    // Topic A's revision opens its reconsideration (positive) while topic B stays as it was.
    const first = `Log corrected ${unique}`;
    revise(fixture, 1, first);
    await topicAt(fixture, a + 1);
    for (const page of fixture.pages) {
      await expect(reconsiderationPanel(page).locator("#decision-reconsideration-heading")).toHaveText(openHeading(1, 1), cliLive);
      await expect(officialContent(page).locator("#official-current-heading")).toHaveText("Official version 1 (under reconsideration)");
    }
    await unchanged(other);

    // The owner confirms at Topic v{a+1}; a later recorded change makes that confirmation not count at the new topic version.
    const ownerReason = `Nothing in the log changes the decision ${unique}`;
    const confirmation = await confirmNoChange(owner, ownerReason);
    expect(confirmation.result).toMatchObject({ reconsideration: 1, closed: false });
    for (const page of fixture.pages) await expect(reconsiderationPanel(page).locator("#decision-no-change-tally")).toHaveText(tally(1, 2, a + 1), cliLive);
    const second = `Log extended ${unique}`;
    revise(fixture, 2, second);
    await topicAt(fixture, a + 2);
    for (const page of fixture.pages) {
      await expect(reconsiderationPanel(page).locator("#decision-no-change-tally")).toHaveText(tally(0, 2, a + 2), cliLive);
      await expect(reconsiderationRecord(officialContent(page), "official", 1).locator("li[data-opened]")).toHaveCount(2);
      await expect(officialContent(page).locator("ol#official-reconsiderations > li")).toHaveCount(1);
    }
    const stale = new RegExp(`^${escape(`${handles[0]}: ${ownerReason} · Topic v${a + 1} · `)}.+ UTC${escape(` — does not count at Topic v${a + 2}`)}$`);
    for (const page of [observer, consultant]) await expect(reconsiderationPanel(page).locator("#decision-no-change-confirmations > li")).toHaveText([stale]);
    // The owner may confirm again at the new topic version.
    await expect(disclosure(reconsiderationPanel(owner), "Confirm no change needed")).toHaveCount(1);

    // S-09 of topic A marks which change opened the reconsideration and which joined it.
    const impact = await openImpactReview<ImpactReviewRead>(consultant, fixture.topic);
    expect(impact.value.changes).toHaveLength(2);
    await expect(impactChange(consultant, a + 1).locator(`#impact-change-v${a + 1}-official-1-reconsideration`)).toHaveText("This change opened reconsideration 1.");
    await expect(impactChange(consultant, a + 2).locator(`#impact-change-v${a + 2}-official-1-reconsideration`)).toHaveText("Reconsideration 1 was already open; this change was added to its causes.");
    const section = impactReview(consultant).locator("section#impact-reconsideration");
    await expect(section.getByRole("heading", { level: 2, name: "Reconsideration", exact: true })).toBeVisible();
    await expect(reconsiderationRecord(section, "impact", 1)).toHaveAttribute("data-reconsideration-state", "open");
    await expect(reconsiderationRecord(section, "impact", 1)).toContainText(revisedCause(title, 1, a + 1, first));
    await expect(section.getByRole("link", { name: "Open decision and consensus (S-08)", exact: true })).toHaveAttribute("href", routes.decision(fixture.topic));

    // Topic B is still as it was, on S-02 and on its S-09.
    await unchanged(other);
    const elsewhere = await openImpactReview<ImpactReviewRead>(other.pages[2], other.topic);
    expect(elsewhere.value.changes).toEqual([]);
    expect(Object.keys(elsewhere.value)).not.toContain("reconsiderations");
    await expect(impactReview(other.pages[2]).locator("#impact-reconsideration")).toHaveCount(0);
  } finally {
    await fixture.close();
    await other?.close();
  }
});

/**
 * Seeds the topic with a Topic members material `Pilot log`, aligns both related members on one key question, agrees on
 * `Adopt a written-decision pilot` and has the observer officialize it as official version 1 at Topic v{a}.
 */
async function officialFixture(browser: Browser, label: string): Promise<Official> {
  let material = "";
  let title = "";
  const fixture = await setupDecisionTopic(browser, `reconsideration-${label}`, (directory, topic, unique) => {
    title = `Pilot log ${unique}`;
    material = workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "pilot-log.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
  });
  try {
    const observer = fixture.pages[1];
    const flow = await agreeOnWording(fixture, "Agree", { wording: `Adopt a written-decision pilot ${fixture.unique}` });
    await openPreview(observer);
    const { response } = await officialize(observer);
    expect(response.ok(), await response.text()).toBe(true);
    expect((await response.json()).official_version).toBe(1);
    for (const page of fixture.pages) await expect(page.locator("#decision-official-status")).toHaveText(statusLine(1, flow.topicVersion));
    return { ...fixture, material, title, flow, a: flow.topicVersion };
  } catch (error) {
    await fixture.close();
    throw error;
  }
}

/** Revises `Pilot log` from `version` to the next version through the CLI as the topic owner. */
function revise(fixture: Official, version: number, reason: string) {
  workbench(fixture.directory, fixture.topic, handles[0], { ReviseMaterial: { material_id: fixture.material, version, filename: "pilot-log.md", body: `# ${fixture.title} v${version + 1}`, reason } });
}

/** Waits until every page's S-08 shows `version` after a CLI change. */
async function topicAt(fixture: Official, version: number) {
  const [owner, ...others] = fixture.pages;
  await expect(decisionPanel(owner).locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${version} ·`, cliLive);
  for (const page of others) await expectTopicVersionOf(decisionPanel(page), decisionPanel(owner));
}

/** Every identifier in `text` is one of `allowed` (the test's unique marker inside texts is not an identifier of the read). */
function onlyIds(text: string, unique: string, allowed: string[]) {
  const permitted = new Set(allowed.map(id => id.toLowerCase()));
  for (const id of text.split(unique).join("").match(uuids) ?? []) expect(permitted.has(id.toLowerCase()), id).toBe(true);
}
