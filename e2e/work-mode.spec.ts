import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import type { AttentionListRead } from "./support";
import {
  areaRoot, artifactPanel, ask, attentionRead, expectGateAttentionApplied, captureSources, choose, clientRelay, clientReady, commandId,
  conceptsPanel, contextHeader, contextSummary, cookieOf, createConcept, decisionPanel, endKey, expectFormOutcome, expectFormStatus,
  expectWorkModeConfirm, expectWorkModePlace, exportedHandoff, exportResult, form, formOpener, formRegion,
  formUnknown, generatePrd, goToArea, handoffPanel, homeViaNavigation, impactReview, live,
  loseNextResponse, mainSettled, markDocument, materialBody, meaningItem, noLeaks, notificationsRegion,
  officialContent, officializedWithPremise, onlyIds, openArtifacts, openClientRelay, openConcepts, openEvidence,
  openDisclosure, openHandoff, openHome, openImpactReview, openMembersFixture, openOfficialView, openPrivatePanel,
  openSession, openSettings, openTopic, openTopicForm, poseClientQuestion, previewedHandoff, privatePanel,
  materialAction, privatePanelToggle, proveWriteControls, qaArticle, recordRelation, reconnect, register, relationItem,
  reloadWorkModeDocument, run, seedMembersTopic, seedTopicAccounts, setupDecisionTopic, shareItem,
  sharingPreview, signIn, signOut, submitForm, switchToFullWork, switchToSimpleView, topicCommit, topicLine,
  topicRevoked, workbench, workMode, workModeAnnounce, workModeConfirm, workModeFloor, workModeFull,
  workModeKeep, workModeNote, workModeSimple, workModeSimpleNote, workModeState, workModeStay,
  workModeSwitch, WORK_MODE_COOKIE, writeControls, setWorkModeCookie,
} from "./support";

for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD"]) {
  if (!process.env[name]) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const CONSULTANT = "tracer_consultant";

/** All controls observed in full work are positive controls for the empty simple-view sweep, then return unchanged. */
async function roundTrip(page: Page, surface: Locator, offered: readonly string[], held = false) {
  await expect.poll(() => writeControls(page.locator("body"))).toEqual(expect.arrayContaining([...offered]));
  const full = await writeControls(page.locator("body"));
  await workModeFloor(page, surface);
  await switchToSimpleView(page, held ? { held: "keep" } : {});
  await expect(workModeNote(page)).toHaveText(workModeSimpleNote);
  await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
  await workModeFloor(page, surface);
  await switchToFullWork(page);
  await expect.poll(() => writeControls(page.locator("body"))).toEqual(full);
}

test("work mode starts in full work at every width and on a phone, changes only by the explicit switch and is remembered by the browser", async ({ browser }) => {
  test.setTimeout(300_000);
  const fixture = await openMembersFixture(browser, "mode-browser");
  seedMembersTopic(fixture, "mode-browser");
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });
  const other = await browser.newContext();
  try {
    const page = await phone.newPage();
    await signIn(page, OWNER, process.env.TRACER_OWNER_PASSWORD!);
    await expect(workModeState(page)).toHaveText(workModeFull);
    await expect(workModeAnnounce(page)).toBeEmpty();
    await expect(workModeSwitch(page)).toHaveAccessibleName("Switch to simple view");
    await expect(page.getByRole("button", { name: "Open a topic", exact: true })).toBeVisible();
    await expectWorkModePlace(page, "standalone");
    await workModeFloor(page, page.locator("main"));
    const url = page.url();
    const sameDocument = await markDocument(page);
    let documents = 0;
    const countDocuments = (request: Request) => { if (request.isNavigationRequest() && request.resourceType() === "document") documents++; };
    page.on("request", countDocuments);
    await switchToSimpleView(page);
    await sameDocument();
    expect(page.url()).toBe(url);
    expect(documents).toBe(0);
    page.off("request", countDocuments);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    const cookie = (await cookieOf(page, WORK_MODE_COOKIE))!;
    expect(cookie).toMatchObject({ value: "simple", path: "/", sameSite: "Lax", httpOnly: false });
    expect(cookie.expires).toBeGreaterThan(Date.now() / 1000 + 300 * 86400);
    await workModeFloor(page, page.locator("main"));
    const html = await reloadWorkModeDocument(page);
    expect(html).toContain(workModeSimple);
    expect(html).not.toContain("Open a topic");
    await expect(workModeAnnounce(page)).toBeEmpty();
    const tab = await phone.newPage();
    await openHome(tab);
    await expect(workModeState(tab)).toHaveText(workModeSimple);
    const independent = await other.newPage();
    await signIn(independent, OWNER, process.env.TRACER_OWNER_PASSWORD!);
    await expect(workModeState(independent)).toHaveText(workModeFull);
    await signOut(page);
    await expect(workMode(page)).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Sign in", exact: true })).toBeVisible();
    await signIn(page, OWNER, process.env.TRACER_OWNER_PASSWORD!);
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await setWorkModeCookie(independent, "bogus");
    await openHome(independent);
    await expect(workModeState(independent)).toHaveText(workModeFull);
  } finally {
    await Promise.all([phone.close(), other.close(), fixture.close()]);
  }
});

test("simple view on the home, the overview and the main-flow areas leaves only reading and points to full work, and full work brings every control back", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await setupDecisionTopic(browser, "mode-main", (directory, topic, unique) => {
    const material = register(directory, topic, `Mode material ${unique}`).target_id;
    workbench(directory, topic, OWNER, { RecordClaim: {
      body: `A bounded pilot ${unique}`, form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null,
    } });
  });
  try {
    const [page] = fixture.pages;
    const { topic, unique } = fixture;
    // Record the baseline only once the home's attention list the page asked for is drawn, so unread items left on the shared accounts are in it.
    const settled = attentionRead<AttentionListRead>(page, null, () => true);
    await openHome(page);
    await expectGateAttentionApplied(page, "home", (await settled).list);
    await roundTrip(page, page.locator("main"), ["Open a topic"]);
    await openTopic(page, topic);
    // Overview may have no remaining attention action; the full sweep is still captured before the absence assertion.
    await roundTrip(page, areaRoot(page, "overview"), []);
    await goToArea(page, "evidence");
    await expect(contextSummary(page)).toBeVisible();
    await roundTrip(page, areaRoot(page, "evidence"), ["Record a claim", "Register a material"]);
    await openSession(page);
    const question = `Which bounds apply ${unique}?`;
    await ask(page, question);
    await roundTrip(page, privatePanel(page), ["Write a private insight"]);
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
    await shareItem(privatePanel(page), "Share Q&A 1").click();
    await expect(sharingPreview(page)).toBeVisible();
    const recipient = sharingPreview(page).getByRole("checkbox", { name: OBSERVER, exact: true });
    await recipient.check();
    await expect.poll(() => writeControls(page.locator("body"))).toEqual(expect.arrayContaining(["Share"]));
    await switchToSimpleView(page, { held: "keep" });
    await expect(sharingPreview(page)).toBeHidden();
    await expect(qaArticle(page, question)).toBeVisible();
    await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "true");
    await expect.poll(() => writeControls(privatePanel(page))).toEqual([]);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await workModeFloor(page, privatePanel(page));
    await proveWriteControls(page);
    // Back in full work, the preview the simple view hid is there as it was.
    await switchToFullWork(page);
    await expect(sharingPreview(page)).toBeVisible();
    await expect(recipient).toBeChecked();
    await switchToSimpleView(page, { held: "keep" });
    await expect(sharingPreview(page)).toBeHidden();
    // The read toggle still closes and reopens the same panel, keeping the past answer. Closing the panel closes the preview opened in
    // it (nothing of it was on its way), so full work comes back without it.
    await privatePanel(page).getByRole("button", { name: "Close private questions", exact: true }).click();
    await openPrivatePanel(page);
    await expect(qaArticle(page, question)).toBeVisible();
    await switchToFullWork(page);
    await expect(sharingPreview(page)).toHaveCount(0);
    await expect(shareItem(privatePanel(page), "Share Q&A 1")).toBeVisible();
    // A fresh frame clears only this test's retained sharing choice before the next independent surface sweep.
    await openEvidence(page, topic);
    await switchToSimpleView(page);
    const source = page.getByRole("article").filter({ has: page.getByRole("heading", { name: `Mode material ${unique}`, exact: true }) });
    await materialAction(source, "Open material", { title: `Mode material ${unique}` }).click();
    await expect(materialBody(source)).toContainText(`Mode material ${unique}`);
    await openDisclosure(source, "Version history");
    await source.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(materialBody(source)).toContainText(`Mode material ${unique}`);
    await expect(contextSummary(page)).toBeVisible();
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await switchToFullWork(page);
    await goToArea(page, "understanding");
    await roundTrip(page, areaRoot(page, "understanding"), ["Check your understanding", "Record your stance"]);
    await goToArea(page, "decision");
    await openOfficialView(page);
    await roundTrip(page, areaRoot(page, "decision"), ["Propose a decision wording"]);
    await expect(officialContent(page).getByRole("button", { name: "Reload official content", exact: true })).toBeVisible();
    for (const [area, names] of [["evidence", ["Record a claim", "Register a material"]], ["understanding", ["Check your understanding", "Record your stance"]], ["decision", ["Propose a decision wording"]]] as const) {
      await goToArea(page, area);
      // The Official view keeps exploration authoring hidden: return explicitly before its full-work positive control.
      if (area === "evidence") await contextHeader(page).getByRole("button", { name: "Exploration view", exact: true }).click();
      await expect.poll(() => writeControls(page.locator("body"))).toEqual(expect.arrayContaining([...names]));
    }
  } finally { await fixture.close(); }
});

test("simple view on the other areas and the settings leaves only reading and points to full work", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture } = await officializedWithPremise(browser, "mode-other");
  try {
    const [page] = fixture.pages;
    const { topic, unique } = fixture;
    await openArtifacts(page, topic);
    await generatePrd(page);
    await roundTrip(page, artifactPanel(page), ["Generate a draft"]);
    await openHandoff(page, topic);
    await choose(page, { target: "Review agent", purpose: `Review bounds ${unique}`, select: ["official-1"], confirm: ["official-1"] });
    await previewedHandoff(page);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual(expect.arrayContaining(["Choose what to hand off", "Export bundle"]));
    const previewWrites = await writeControls(page.locator("body"));
    await switchToSimpleView(page, { held: "keep" });
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await workModeFloor(page, handoffPanel(page));
    await switchToFullWork(page);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual(previewWrites);
    await exportedHandoff(page);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual(expect.arrayContaining(["Record the delivery"]));
    const exportedWrites = await writeControls(page.locator("body"));
    for (const name of ["Download JSON", "Copy JSON"]) await expect(exportResult(page).getByRole("button", { name, exact: true })).toBeVisible();
    await switchToSimpleView(page);
    for (const name of ["Download JSON", "Copy JSON"]) await expect(exportResult(page).getByRole("button", { name, exact: true })).toBeVisible();
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await workModeFloor(page, handoffPanel(page));
    await switchToFullWork(page);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual(exportedWrites);
    await openConcepts(page, topic);
    await createConcept(page, { term: "Account", text: `Billing party ${unique}` });
    await createConcept(page, { term: "Order", text: `Purchase ${unique}` });
    await recordRelation(page, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1) });
    await roundTrip(page, conceptsPanel(page), ["Create a concept"]);
    await switchToSimpleView(page);
    await relationItem(page, 1).getByRole("link", { name: "Concept 2 “Order” · meaning 2 · version 1", exact: true }).click();
    await expect(meaningItem(page, 2)).toBeInViewport();
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await switchToFullWork(page);
    await openImpactReview(page, topic);
    // The objection is offered to a member who is not related; the owner, who
    // is related, never sees it (the read's `viewer_may_raise`).
    const [, , consultant] = fixture.pages;
    await openImpactReview(consultant, topic);
    await roundTrip(consultant, impactReview(consultant), ["Raise a participation objection"]);
    await roundTrip(page, impactReview(page), ["Register an execution"]);
    await openClientRelay(page, topic);
    await poseClientQuestion(page, `Who reviews the pilot ${unique}?`);
    await roundTrip(page, clientRelay(page), ["Record a relay", "Record the client's answer"]);
    await openSettings(page, topic);
    await roundTrip(page, areaRoot(page, "settings"), ["Change your notification settings"]);
    await switchToSimpleView(page);
    await expect(notificationsRegion(page).getByRole("definition").first()).toBeVisible();
    await expect(workModeNote(page)).toHaveText(workModeSimpleNote);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await switchToFullWork(page);
  } finally { await fixture.close(); }
});

test("switching while editing says what is kept, can be cancelled, and full work brings back the open forms, their input and the request whose result was lost", async ({ browser }) => {
  test.setTimeout(600_000);
  const fixture = await setupDecisionTopic(browser, "mode-input", () => {});
  try {
    const [page] = fixture.pages;
    const { topic, unique } = fixture;
    await goToArea(page, "evidence");
    const claim = await form(page, "Record claim");
    const body = `Member draft ${unique}`;
    await claim.getByLabel("Claim body", { exact: true }).fill(body);
    const purpose = await form(page, "Revise purpose");
    await purpose.getByLabel("Purpose", { exact: true }).fill(`New purpose ${unique}`);
    const invariant = await form(page, "Propose invariant");
    const statement = `Keep scope bounded ${unique}`;
    await invariant.getByLabel("Statement", { exact: true }).fill(statement);
    await invariant.getByLabel("Source", { exact: true }).fill("Team charter");
    await invariant.getByLabel("Applicability", { exact: true }).fill("Every pilot run");
    const lost = await loseNextResponse(page, "submit_workbench");
    await invariant.getByRole("button", { name: "Propose invariant", exact: true }).click();
    await expectFormStatus(page, "propose-invariant", formUnknown);
    const original = lost();
    expect(JSON.parse(original.body).request.command_id).toEqual(commandId);
    const beforeCookie = await cookieOf(page, WORK_MODE_COOKIE);
    await workModeSwitch(page).click();
    await expectWorkModeConfirm(page, { unsent: 2, unconfirmed: 1 });
    await workModeFloor(page, page.locator("main"));
    await expect(workModeState(page)).toHaveText(workModeFull);
    expect(await cookieOf(page, WORK_MODE_COOKIE)).toEqual(beforeCookie);
    await workModeStay(page).click();
    await expect(workModeConfirm(page)).toHaveCount(0);
    await expect(workModeSwitch(page)).toBeFocused();
    await expect(claim.getByLabel("Claim body", { exact: true })).toHaveValue(body);
    await expect(purpose.getByLabel("Purpose", { exact: true })).toHaveValue(`New purpose ${unique}`);
    await workModeSwitch(page).click();
    await expectWorkModeConfirm(page, { unsent: 2, unconfirmed: 1 });
    await workModeKeep(page).click();
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeSwitch(page)).toBeFocused();
    for (const base of ["record-claim", "revise-purpose", "propose-invariant"]) await expect(formRegion(page, base)).toBeHidden();
    await expect(formRegion(page, "record-claim").getByLabel("Claim body", { exact: true })).toHaveValue(body);
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await goToArea(page, "overview");
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await goToArea(page, "evidence");
    await switchToFullWork(page);
    await expect(formOpener(page, "Record claim")).toHaveAttribute("aria-expanded", "true");
    await expect(claim.getByLabel("Claim body", { exact: true })).toHaveValue(body);
    await expect(purpose.getByLabel("Purpose", { exact: true })).toHaveValue(`New purpose ${unique}`);
    await expect(invariant.getByLabel("Statement", { exact: true })).toHaveValue(statement);
    await expectFormStatus(page, "propose-invariant", formUnknown);
    const confirming = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench") && response.ok());
    await submitForm(page, invariant, "Propose invariant", topicCommit("workbench"));
    expect((await confirming).request().postData()).toBe(original.body);
    await expectFormOutcome(page, "propose-invariant", "Invariant proposed.");
    await expect(page.getByText(statement, { exact: true })).toHaveCount(1);
    await homeViaNavigation(page);
    await openTopicForm(page);
    const title = page.getByLabel("Title", { exact: true });
    await title.fill(`Home draft ${unique}`);
    await workModeSwitch(page).click();
    await expectWorkModeConfirm(page, { unsent: 1 });
    await workModeKeep(page).click();
    await switchToFullWork(page);
    await expect(title).toHaveValue(`Home draft ${unique}`);
    await openEvidence(page, topic);
    await form(page, "Record claim");
    await switchToSimpleView(page);
    await expect(workModeConfirm(page)).toHaveCount(0);
    await switchToFullWork(page);
  } finally { await fixture.close(); }
});

test("switching keeps the place, the versions and the official view, moving between areas, topics and the home keeps the mode, and a live revocation keeps it without a second announcement", async ({ browser }) => {
  test.setTimeout(600_000);
  const { fixture } = await officializedWithPremise(browser, "mode-place");
  try {
    const [, , page] = fixture.pages;
    const { directory, topic, unique } = fixture;
    const outside = seedTopicAccounts(directory, `mode-private-${unique}`, {
      owner: OWNER, title: `Private mode topic ${unique}`, purpose: "Private boundary", members: [], related: [],
    });
    await captureSources(page);
    await openTopic(page, topic);
    await goToArea(page, "decision");
    await openOfficialView(page);
    const line = await topicLine(page).innerText();
    const url = page.url();
    const sameDocument = await markDocument(page);
    const official = contextHeader(page).getByRole("button", { name: "Official view", exact: true });
    await switchToSimpleView(page);
    expect(page.url()).toBe(url);
    await expect(topicLine(page)).toHaveText(line);
    await expect(official).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(page)).toBeVisible();
    await sameDocument();
    await clientReady(page);
    for (const area of ["understanding", "evidence", "decision"] as const) {
      await goToArea(page, area);
      await mainSettled(page);
      await expect(workModeState(page)).toHaveText(workModeSimple);
      // The content views are offered on the evidence and decision areas
      // only (as in full work); understanding never shows the toggle, so its
      // absence there is not the mode hiding it.
      const officialHere = contextHeader(page).getByRole("button", { name: "Official view", exact: true });
      if (area === "understanding") {
        await expect(officialHere).toHaveCount(0);
      } else {
        await expect(officialHere).toHaveAttribute("aria-pressed", "true");
      }
      await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
      await workModeFloor(page, areaRoot(page, area));
    }
    const modeHtml = await workMode(page).innerHTML();
    onlyIds(modeHtml, unique, []);
    expect(modeHtml).not.toContain(topic);
    await homeViaNavigation(page);
    await expect(workModeState(page)).toHaveText(workModeSimple);
    // Both destinations are arrival refusals; the mode area and its empty announcement must be byte-identical.
    await openTopic(page, outside.topic, null);
    await expect(page.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    await expect(workModeAnnounce(page)).toBeEmpty();
    await expect(topicRevoked(page)).toHaveCount(0);
    const denied = await workMode(page).innerHTML();
    await openTopic(page, randomUUID(), null);
    await expect(page.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    expect(await workMode(page).innerHTML()).toBe(denied);
    await expect(topicRevoked(page)).toHaveCount(0);
    await expectWorkModePlace(page, "standalone");
    await openEvidence(page, topic);
    await expectWorkModePlace(page, "header");
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeAnnounce(page)).toBeEmpty();
    // A Topic change is observed live BEFORE any Read again or reconnect.
    workbench(directory, topic, OWNER, { ProposeInvariant: { statement: `Live mode invariant ${unique}`, source: "Review", applicability: "Pilot" } });
    await expect(page.getByText(`Live mode invariant ${unique}`, { exact: true })).toBeVisible(live);
    run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", CONSULTANT]);
    await expect(topicRevoked(page)).toBeVisible(live);
    // The live refusal is announced by its alert wrapper (the refusal
    // screen's own design); the heading carries no role itself.
    await expect(page.getByRole("main").getByRole("alert")).toContainText("Topic unavailable");
    await expectWorkModePlace(page, "standalone");
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeAnnounce(page)).toBeEmpty();
    await noLeaks(page, [`Officialization mode-place ${unique}`, `Live mode invariant ${unique}`]);
    await reconnect(page);
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeAnnounce(page)).toBeEmpty();
    run(["admin", "topic-member", "admit", "--topic", topic, "--actor-id", outside.accountId(OWNER), "--member-handle", CONSULTANT]);
    await expectWorkModePlace(page, "header");
    await expect(workModeState(page)).toHaveText(workModeSimple);
    await expect(workModeAnnounce(page)).toBeEmpty();
    await expect.poll(() => writeControls(page.locator("body"))).toEqual([]);
    await switchToFullWork(page);
  } finally { await fixture.close(); }
});
