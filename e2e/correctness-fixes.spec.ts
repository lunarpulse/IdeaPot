import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test, type Locator } from "@playwright/test";
import {
  homeTopicCard, noLeaks, onlyIds, openDecision, openHome, openTopic, recordAnchor, recordTail, registerMaterial, routes, seedTopic, signIn,
  summarySection, surfacesOf, topicLine, workbench,
} from "./support";

const OWNER = "tracer_owner";
const OBSERVER = "tracer_observer";
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI, TRACER_OWNER_PASSWORD and TRACER_OBSERVER_PASSWORD");

// The server summary's section heading (crates/application/src/services/workbench.rs) and the exact catalog sentences under it
// (crates/web/src/i18n/en.rs).
const DISAGREEMENTS = "Disagreements and limits";
const objectionLine = (handle: string, claim: string, status: "under review" | "unresolved") => `Objection by ${handle} to “${claim}” — ${status}`;
const countedOne = "1 open objection(s) cite evidence you cannot access.";

test("an open objection reaches another member's overview and decision summaries, and one citing evidence that member cannot access is only counted", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-correctness-summary-"));
  const contexts = await Promise.all([0, 1].map(() => browser.newContext({ viewport: { width: 1440, height: 900 } })));
  try {
    const unique = randomUUID();
    const topic = seedTopic(directory, `correctness-summary-${unique}`, {
      owner: OWNER, title: `Open objections ${unique}`, purpose: `Keep the disagreements in the summary ${unique}`, members: [OBSERVER],
      related: [{ handle: OWNER, reason: `Owns the pilot ${unique}` }, { handle: OBSERVER, reason: `Reviews the pilot ${unique}` }],
    });
    const as = (handle: string, action: unknown) => workbench(directory, topic, handle, action).target_id;
    const secret = { title: `Owner only notes ${unique}`, body: `Owner only body ${unique}` };
    const material = registerMaterial(directory, topic, OWNER, { filename: "owner-notes.md", title: secret.title, body: `# ${secret.body}`, audience: "Only me" }).target_id;
    const bodies = {
      c1: `Two teams join the pilot ${unique}`, c2: `The notes confirm the budget ${unique}`, c3: `The pilot starts in May ${unique}`, c4: `The pilot needs no training ${unique}`,
    };
    // If premises: the server lists them under the conditions, so the only claim links under the disagreements are the open objections' own.
    const claim = (body: string, evidence: { material_id: string; version: number }[] = []) =>
      as(OWNER, { RecordClaim: { body, form: "Claim", state: "If premise", evidence, condition: null, scope: null, review_result: null } });
    const c1 = claim(bodies.c1);
    const c2 = claim(bodies.c2, [{ material_id: material, version: 1 }]);
    const c3 = claim(bodies.c3);
    const c4 = claim(bodies.c4);
    const raise = (handle: string, claimId: string, reason: string, cited: { material_id: string; version: number } | null = null) =>
      as(handle, { RaiseObjection: { claim_id: claimId, version: 1, cited_evidence: cited, reason } });
    const resolve = (objection: string, status: "Unresolved" | "Rejected") =>
      as(OWNER, { ResolveObjection: { objection_id: objection, version: 1, claim_version: 1, status, known_reason: null, state: "If premise", evidence: [], condition: null, result: `${status} by the owner ${unique}` } });
    const reviewing = raise(OBSERVER, c1, `Only one team signed up ${unique}`);
    raise(OWNER, c2, `The notes are a draft ${unique}`, { material_id: material, version: 1 });
    resolve(raise(OBSERVER, c3, `The sites open in June ${unique}`), "Unresolved");
    resolve(raise(OBSERVER, c4, `Training is required ${unique}`), "Rejected");
    const [owner, observer] = await Promise.all(contexts.map(context => context.newPage()));

    // The observer cannot access the owner's notes: the owner's objection citing them is only counted.
    await signIn(observer, OBSERVER, observerPassword!);
    const shown = [objectionLine(OBSERVER, bodies.c1, "under review"), objectionLine(OBSERVER, bodies.c3, "unresolved")];
    await openTopic(observer, topic);
    const overview = summarySection(observer, DISAGREEMENTS);
    await expect(overview.getByText(/^Objection by /)).toHaveText(shown);
    await expect(overview.getByText(countedOne, { exact: true })).toBeVisible();
    for (const hidden of [bodies.c2, bodies.c4, OWNER]) await expect(overview).not.toContainText(hidden);
    // Scoped to the section (the claim itself is on the page elsewhere): neither its markup nor its accessibility tree names the
    // counted objection's raiser, its claim or that claim's anchor.
    const onlyCounted = async (section: Locator) => {
      for (const surface of [await section.evaluate(element => element.outerHTML), await section.ariaSnapshot()]) {
        for (const hidden of [OWNER, bodies.c2, recordAnchor("claim", c2)]) expect(surface).not.toContain(hidden);
      }
    };
    await onlyCounted(overview);
    const links = overview.getByRole("link");
    await expect(links).toHaveText([`View claim: ${bodies.c1}`, `View claim: ${bodies.c3}`]);
    await expect(links.first()).toHaveAttribute("href", `${routes.evidence(topic)}#${recordAnchor("claim", c1)}`);
    await noLeaks(observer, [secret.title, secret.body, material, recordTail(material)]);
    const seen = await surfacesOf(observer);
    for (const surface of [seen.html, seen.tree, seen.title]) onlyIds(surface, unique, [topic]);

    // The link lands on the claim's record, where the objection's card is.
    await links.first().click();
    await observer.waitForURL(url => url.pathname === routes.evidence(topic) && url.hash === `#${recordAnchor("claim", c1)}`);
    await expect(observer.locator(`#${recordAnchor("claim", c1)}`).locator(`#${recordAnchor("objection", reviewing)}`)).toBeVisible();

    // The decision screen's summary says the same.
    await openDecision(observer, topic);
    const decision = summarySection(observer, DISAGREEMENTS);
    await expect(decision.getByText(/^Objection by /)).toHaveText(shown);
    await expect(decision.getByText(countedOne, { exact: true })).toBeVisible();
    await onlyCounted(decision);
    await expect(decision.getByRole("link").first()).toHaveAttribute("href", `#${recordAnchor("claim", c1)}`);
    await noLeaks(observer, [secret.title, secret.body, material, recordTail(material)]);

    // Positive control: the owner, who can access the notes, sees the same objection as an ordinary line and no count.
    await signIn(owner, OWNER, ownerPassword!);
    await openTopic(owner, topic);
    const own = summarySection(owner, DISAGREEMENTS);
    await expect(own.getByText(/^Objection by /)).toHaveText([shown[0], objectionLine(OWNER, bodies.c2, "under review"), shown[1]]);
    await expect(own).not.toContainText("cite evidence you cannot access");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("the home topic card names the topic version the header shows", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-correctness-card-"));
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  try {
    const unique = randomUUID();
    const title = `Card names the topic ${unique}`;
    const topic = seedTopic(directory, `correctness-card-${unique}`, { owner: OWNER, title, purpose: `First purpose ${unique}`, members: [], related: [] });
    // The purpose changes twice; the title (its own content version) never does.
    workbench(directory, topic, OWNER, { RevisePurpose: { purpose_version: 1, purpose: `Second purpose ${unique}`, reason: `Narrower scope ${unique}` } });
    workbench(directory, topic, OWNER, { RevisePurpose: { purpose_version: 2, purpose: `Third purpose ${unique}`, reason: `Narrower again ${unique}` } });
    const page = await context.newPage();
    await signIn(page, OWNER, ownerPassword!);
    await openTopic(page, topic);
    await expect(topicLine(page)).toHaveText(/^Purpose v3 · Topic v\d+$/);
    const version = Number((await topicLine(page).innerText()).match(/Topic v(\d+)$/)![1]);
    expect(version).toBeGreaterThan(1);
    await openHome(page);
    const card = homeTopicCard(page, title);
    await expect(card.getByText(`Topic v${version}`, { exact: true })).toBeVisible();
    await expect(card).not.toContainText(/Version \d/);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
