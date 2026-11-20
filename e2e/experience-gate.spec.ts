import { randomUUID } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Page, TestInfo } from "@playwright/test";
import {
  agreeOnWording, ask, bodyFloor, budgetAttachments, BUDGET_LIMITS, choose, compactViewport,
  coverPrimary, createConcept, endKey, expandEverything, expectEverythingExpanded, exportedHandoff, expectPrimaryAction, formOpener, GATE_SCREENS,
  generatePrd, holdNextResponse, materialBody, materialContent, materialRecord, NAMED_COMPONENT_SCREENS, officializedWithPremise, onlyIds, openArtifacts,
  openClientRelay, openConcepts, openHandoff, openPrivatePanel, openSession, plantBudgetButtons, plantControl, plantEmptyField, plantGateDisclosures,
  poseClientQuestion, previewedHandoff, primaryActionOf, privatePanel, privatePanelToggle, recordRelation,
  reportDefaultViewBudget, sameNamedActions, seedPremiseClaims, seedTopic, setupDecisionTopic,
  shareItem, sharingPreview, signIn, signOut, surfacesOf, visitGateScreen, workbench, workModeFull, workModeState, workspaceNav,
} from "./support";
import type { DecisionFixture, GateScreen, PremiseClaims } from "./support";

const OWNER = "tracer_owner";
for (const name of ["IDEAPOT_CLI", "TRACER_OWNER_PASSWORD", "TRACER_OBSERVER_PASSWORD", "TRACER_CONSULTANT_PASSWORD", "DEMO_JIMIN_PASSWORD"]) {
  if (!process.env[name]) throw new Error(`Set ${name} for the experience gate`);
}
const desktop = { width: 1440, height: 900 };
const mainFlow = ["topic-overview", "topic-evidence", "topic-understanding", "topic-decision"] as const;
const otherAreas = ["topic-concepts", "topic-impact", "topic-artifacts", "topic-handoff", "topic-client-relay", "topic-settings"] as const;

/** The component inventory must not silently introduce a surface missing from the whole-page inventory. */
function expectInventories(page: Page) {
  expect(GATE_SCREENS).toHaveLength(14);
  for (const screen of new Set(Object.values(NAMED_COMPONENT_SCREENS))) {
    if (!["private-panel", "sharing-preview", "client-relay-invalid"].includes(screen)) expect(GATE_SCREENS).toContain(`topic-${screen}`);
  }
  expect([...mainFlow, ...otherAreas]).toEqual(GATE_SCREENS.filter(screen => screen.startsWith("topic-") && screen !== "topic-refused"));
  for (const screen of GATE_SCREENS) {
    const action = primaryActionOf(page, screen);
    if (screen === "topic-refused") expect(action).toBeNull();
    else expect(action, `${screen} resolves its registered primary action`).not.toBeNull();
  }
  expect(() => formOpener(page, "Not a registered on-demand form")).toThrow("not an on-demand form");
}

async function screenFloor(page: Page, screen: GateScreen, testInfo: TestInfo, expand = false) {
  const primary = primaryActionOf(page, screen);
  await bodyFloor(page, primary ? [primary] : []);
  if (primary) await expectPrimaryAction(primary);
  if (screen !== "sign-in") await expect(workModeState(page)).toHaveText(workModeFull);
  if (expand) {
    const opened = await expandEverything(page.getByRole("main"));
    testInfo.annotations.push({ type: "expanded", description: `${screen}: ${opened} disclosures opened` });
    if (screen !== "topic-overview") expect(opened, `${screen} has an expanded-state positive control`).toBeGreaterThan(0);
    await expectEverythingExpanded(page.getByRole("main"));
    await bodyFloor(page);
  }
}

async function identifiersStayScoped(page: Page, unique: string, topic: string, records: string[] = []) {
  for (const surface of Object.values(await surfacesOf(page))) onlyIds(surface, unique, [topic, ...records]);
}

/** Populate auxiliary areas once, then measure fresh frames at both widths without changing the records. */
async function prepareOtherAreaContent(fixture: DecisionFixture): Promise<string> {
  const [page] = fixture.pages;
  await openConcepts(page, fixture.topic);
  await createConcept(page, { term: "Account", text: `Billing party ${fixture.unique}` });
  await createConcept(page, { term: "Order", text: `Purchase ${fixture.unique}` });
  await recordRelation(page, { from: endKey(1, 1, 1), relationType: "depends_on", to: endKey(2, 2, 1) });
  await openArtifacts(page, fixture.topic);
  await generatePrd(page);
  await openHandoff(page, fixture.topic);
  await choose(page, { target: "Review agent", purpose: "Review the bounded pilot", select: ["official-1"], confirm: ["official-1"] });
  await previewedHandoff(page);
  await exportedHandoff(page);
  await openClientRelay(page, fixture.topic);
  await poseClientQuestion(page, `Who reviews the pilot ${fixture.unique}?`);
  // Advance the real context; recording a new claim does not invent a material/claim correction with a recorded cause in impact.
  return workbench(fixture.directory, fixture.topic, OWNER, { RecordClaim: { body: `A further uncertainty ${fixture.unique}`, form: "Claim", state: "Uncertainty", evidence: [], condition: null, scope: null, review_result: null } }).target_id;
}

/** Assistance and sharing retain their opener/region positive controls at the current width. */
async function privateAndSharingFloor(page: Page, question: string | null): Promise<void> {
  await openPrivatePanel(page);
  await bodyFloor(page, [privatePanelToggle(page), privatePanel(page)]);
  await openSession(page);
  if (question) await ask(page, question);
  await expandEverything(privatePanel(page));
  await expectEverythingExpanded(privatePanel(page));
  await bodyFloor(page, [privatePanelToggle(page), privatePanel(page), shareItem(privatePanel(page), "Share Q&A 1")]);
  await shareItem(privatePanel(page), "Share Q&A 1").click();
  await expect(sharingPreview(page)).toBeVisible();
  await bodyFloor(page, [shareItem(privatePanel(page), "Share Q&A 1"), sharingPreview(page)]);
}

test("the sign-in, home, missing-page and refused-topic screens meet the floor on the whole page and show their primary action", async ({ browser }, testInfo) => {
  test.slow();
  const context = await browser.newContext({ viewport: desktop, locale: "en-US" });
  const page = await context.newPage();
  try {
    await visitGateScreen(page, "sign-in");
    await screenFloor(page, "sign-in", testInfo);
    await signIn(page, OWNER, process.env.TRACER_OWNER_PASSWORD!);
    await visitGateScreen(page, "home");
    await screenFloor(page, "home", testInfo, true);
    // The owner-only topic is a real inaccessible-topic control, not merely a missing identifier.
    const directory = mkdtempSync(join(tmpdir(), "ideapot-experience-refused-"));
    let topic: string;
    try {
      topic = seedTopic(directory, `experience-refused-${randomUUID()}`, { owner: OWNER, title: "Experience private topic", purpose: "Exercise a refused frame", members: [], related: [] });
    } finally { rmSync(directory, { recursive: true, force: true }); }
    await visitGateScreen(page, "not-found");
    await screenFloor(page, "not-found", testInfo);
    await signOut(page);
    await signIn(page, "tracer_observer", process.env.TRACER_OBSERVER_PASSWORD!);
    await visitGateScreen(page, "topic-refused", topic);
    expect(primaryActionOf(page, "topic-refused")).toBeNull();
    await screenFloor(page, "topic-refused", testInfo);
  } finally { await context.close(); }
});

test("every main-flow area of a topic with content meets the floor in its default and expanded states, with the private panel and the sharing preview", async ({ browser }, testInfo) => {
  test.slow();
  let claims!: PremiseClaims;
  let objection = "";
  const fixture = await setupDecisionTopic(browser, "experience-main", (directory, topic, unique) => {
    claims = seedPremiseClaims(directory, topic, unique);
    objection = workbench(directory, topic, "tracer_consultant", { RaiseObjection: { claim_id: claims.u, version: 1, cited_evidence: null, reason: `Check the source ${unique}` } }).target_id;
  });
  try {
    expectInventories(fixture.pages[0]);
    const [page] = fixture.pages;
    await page.setViewportSize(desktop);
    await agreeOnWording(fixture, "Agree", { premise: { state: "Conditional assumption", claim: claims.text.p } });
    const records = [claims.material, claims.p, claims.q, claims.u, objection];
    const measured: string[] = [];
    for (const viewport of [desktop, compactViewport]) {
      await page.setViewportSize(viewport);
      for (const screen of mainFlow) {
        await visitGateScreen(page, screen, fixture.topic);
        if (viewport === desktop && screen === "topic-evidence") {
          const source = materialRecord(page, claims.text.material);
          const release = await holdNextResponse(page, "read_workbench_material_reflected");
          try {
            const floor = expandEverything(source).then(() => bodyFloor(page));
            await Promise.all([
              expect(materialContent(source)).toBeVisible(),
              expect(materialContent(source)).toHaveAttribute("aria-busy", "true"),
              expect(floor).rejects.toThrow("expanded disclosure has applied its lazy content"),
            ]);
          } finally {
            await release();
          }
          await expect(materialBody(source)).toHaveText(`# ${claims.text.material}`);
          await expandEverything(source);
          await expectEverythingExpanded(source);
          await bodyFloor(page);
        }
        await screenFloor(page, screen, testInfo, true);
        measured.push(`${screen}@${page.viewportSize()!.width}x${page.viewportSize()!.height}`);
        if (screen === "topic-evidence") {
          const groups = await sameNamedActions(page, screen, testInfo, fixture.unique);
          expect(groups.find(group => group.name === "Review this claim")?.contexts.length).toBeGreaterThanOrEqual(2);
        }
        await identifiersStayScoped(page, fixture.unique, fixture.topic, records);
      }
      await visitGateScreen(page, "topic-evidence", fixture.topic);
      await privateAndSharingFloor(page, viewport === desktop ? `What needs independent review ${fixture.unique}?` : null);
      await identifiersStayScoped(page, fixture.unique, fixture.topic, records);
    }
    expectBothWidths(measured, mainFlow);
  } finally { await fixture.close(); }
});

test("every other area meets the floor in its default and expanded states", async ({ browser }, testInfo) => {
  test.slow();
  const { fixture, claims } = await officializedWithPremise(browser, "experience-other");
  try {
    expectInventories(fixture.pages[0]);
    const [page] = fixture.pages;
    await page.setViewportSize(desktop);
    const changed = await prepareOtherAreaContent(fixture);
    const measured: string[] = [];
    for (const viewport of [desktop, compactViewport]) {
      await page.setViewportSize(viewport);
      for (const screen of otherAreas) {
        await visitGateScreen(page, screen, fixture.topic);
        await screenFloor(page, screen, testInfo, true);
        measured.push(`${screen}@${page.viewportSize()!.width}x${page.viewportSize()!.height}`);
        await sameNamedActions(page, screen, testInfo, fixture.unique);
        await identifiersStayScoped(page, fixture.unique, fixture.topic, [claims.material, claims.p, claims.q, claims.u, changed]);
      }
    }
    expectBothWidths(measured, otherAreas);
  } finally { await fixture.close(); }
});

test("every screen meets the floor at a phone width with the navigation collapsed and opened", async ({ browser }, testInfo) => {
  test.slow();
  let objection = "";
  const { fixture, claims } = await officializedWithPremise(browser, "experience-phone", (directory, topic, unique, seeded) => {
    objection = workbench(directory, topic, "tracer_consultant", { RaiseObjection: { claim_id: seeded.u, version: 1, cited_evidence: null, reason: `Check the source ${unique}` } }).target_id;
  });
  const context = await browser.newContext({ viewport: compactViewport, isMobile: true, hasTouch: true, locale: "en-US" });
  const page = await context.newPage();
  try {
    const changed = await prepareOtherAreaContent(fixture);
    await visitGateScreen(page, "sign-in");
    await screenFloor(page, "sign-in", testInfo);
    await signIn(page, OWNER, process.env.TRACER_OWNER_PASSWORD!);
    for (const screen of GATE_SCREENS.filter(screen => screen !== "sign-in")) {
      await visitGateScreen(page, screen, screen === "topic-refused" ? randomUUID() : fixture.topic);
      const populated = screen === "home" || (screen.startsWith("topic-") && screen !== "topic-refused");
      await screenFloor(page, screen, testInfo, populated);
      if (screen.startsWith("topic-") && screen !== "topic-refused") await identifiersStayScoped(
        page, fixture.unique, fixture.topic, [claims.material, claims.p, claims.q, claims.u, objection, changed],
      );
      if (screen === "home" || screen === "topic-overview") {
        const toggle = page.getByRole("button", { name: "Open navigation", exact: true });
        await expect(toggle).toHaveAttribute("aria-expanded", "false");
        await toggle.click();
        await expect(toggle).toHaveAttribute("aria-expanded", "true");
        await bodyFloor(page, [toggle, workspaceNav(page)]);
        await toggle.click();
        await expect(toggle).toHaveAttribute("aria-expanded", "false");
      }
    }
    await visitGateScreen(page, "topic-evidence", fixture.topic);
    await privateAndSharingFloor(page, `What needs independent review on the phone ${fixture.unique}?`);
    await identifiersStayScoped(page, fixture.unique, fixture.topic, [claims.material, claims.p, claims.q, claims.u, objection, changed]);
  } finally { await context.close(); await fixture.close(); }
});

test("the default view budget is reported for every screen under the contract condition and never fails", async ({ browser }, testInfo) => {
  test.slow();
  const context = await browser.newContext({ viewport: desktop, locale: "en-US" });
  const page = await context.newPage();
  try {
    await visitGateScreen(page, "sign-in");
    const measure = async (screen: GateScreen) => {
      const entry = await reportDefaultViewBudget(page, testInfo, screen, primaryActionOf(page, screen), { condition: "contract" });
      expect(entry).toMatchObject({ screen, condition: "contract", viewport: "1440x900", limits: BUDGET_LIMITS });
      expect(Object.keys(entry.verdict).sort()).toEqual(["buttons", "inputs", "length", "tabStops"]);
      expect(entry.measured.tabStops === null || Number.isInteger(entry.measured.tabStops)).toBe(true);
      onlyIds(JSON.stringify(entry), "", []);
    };
    await measure("sign-in");
    await signIn(page, "jimin", process.env.DEMO_JIMIN_PASSWORD!);
    await visitGateScreen(page, "home");
    await expect(workModeState(page)).toHaveText(workModeFull);
    await measure("home");
    const planted = await plantBudgetButtons(page);
    try {
      const over = await reportDefaultViewBudget(page, testInfo, "home", primaryActionOf(page, "home"));
      expect(over.verdict.buttons).toBe("over");
      const unreachable = await reportDefaultViewBudget(page, testInfo, "home", planted.unreachable);
      expect(unreachable.measured.tabStops).toBeNull();
      expect(unreachable.verdict.tabStops).toBe("over");
    } finally { await planted.remove(); }
    // The home list uses a plain router Link, not an InAppLink that schedules main focus. Read its actual href and use the same settled
    // document visits as every contract row; the budget helper still verifies the real skip-link/main keyboard starting point.
    const topicHref = await page.getByRole("link", { name: "Pilot onboarding scope", exact: true }).getAttribute("href");
    expect(topicHref).toBeTruthy();
    const topic = new URL(topicHref!, page.url()).pathname.split("/").at(-1)!;
    for (const screen of [...mainFlow, ...otherAreas]) {
      await visitGateScreen(page, screen, topic);
      await expect(privatePanelToggle(page)).toHaveAttribute("aria-expanded", "false");
      await expect(workModeState(page)).toHaveText(workModeFull);
      await measure(screen);
    }
    await visitGateScreen(page, "not-found");
    await measure("not-found");
    await visitGateScreen(page, "topic-refused", randomUUID());
    await measure("topic-refused");
    expect(budgetAttachments(testInfo).map(text => JSON.parse(text)).filter(entry => entry.condition === "contract")).toHaveLength(GATE_SCREENS.length);
    for (const text of budgetAttachments(testInfo)) onlyIds(text, "", []);
    expect(() => onlyIds(JSON.stringify({ planted: randomUUID() }), "", [])).toThrow();
  } finally { await context.close(); }
});

test("the floor fails on a planted invisible, off-screen, covered, translucent, undersized or low-contrast control and on a covered primary action", async ({ page }) => {
  test.slow();
  await page.setViewportSize(desktop);
  await signIn(page, OWNER, process.env.TRACER_OWNER_PASSWORD!);
  await visitGateScreen(page, "home");
  await bodyFloor(page);
  const empty = await plantEmptyField(page);
  try {
    for (const viewport of [desktop, compactViewport]) {
      await page.setViewportSize(viewport);
      await expect(empty.control).toHaveValue("");
      await bodyFloor(page, [empty.control]);
      const uncover = await coverPrimary(empty.control);
      try { await expect(bodyFloor(page, [empty.control])).rejects.toThrow("covered when focused"); }
      finally { await uncover(); }
      await bodyFloor(page, [empty.control]);
    }
  } finally { await empty.remove(); await page.setViewportSize(desktop); }
  const disclosures = await plantGateDisclosures(page);
  try {
    await expect(expectEverythingExpanded(disclosures.scope)).rejects.toThrow("every available disclosure is expanded");
    expect(await expandEverything(disclosures.scope)).toBe(5);
    await expectEverythingExpanded(disclosures.scope);
  } finally { await disclosures.remove(); }
  await bodyFloor(page);
  for (const [kind, reason] of [
    ["invisible", "opacity 0.00"], ["zero-size", "without a usable size"],
    ["off-screen", "outside the viewport when focused"], ["covered", "covered when focused"],
    ["transparent", "text contrast 1.00 is below 4.5"], ["undersized", "below 44x44"],
    ["translucent", "opacity 0.50"], ["clipped", "clipped"],
  ] as const) {
    const remove = await plantControl(page, kind);
    try { await expect(bodyFloor(page)).rejects.toThrow(reason); }
    finally { await remove(); }
    await bodyFloor(page);
  }
  const primary = primaryActionOf(page, "home")!;
  const remove = await coverPrimary(primary);
  try { await expect(expectPrimaryAction(primary)).rejects.toThrow("covered by another element"); }
  finally { await remove(); }
  await expectPrimaryAction(primary);
  await bodyFloor(page);
});

/** Coverage is checked against contract dimensions, independently of the loops that perform measurements. */
function expectBothWidths(measured: string[], screens: readonly GateScreen[]): void {
  expect([...measured].sort()).toEqual(screens.flatMap(
    screen => ["1440x900", "390x844"].map(viewport => `${screen}@${viewport}`),
  ).sort());
}
