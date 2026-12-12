/**
 * SM-C2 existence matrix (12.32, retrospective action A7): for each viewer, are the five devices of the requirement "the summary keeps
 * disagreement, uncertainty and access limits" PRESENT on the screens that carry them, each with its path to details?
 *
 * The five devices: an open objection, a `Disputes` relation (kept apart from the objection), conditions (the conditional claim and the decision
 * wording's conditions), uncertainty (the uncertainty claim and the decision wording's known uncertainty) and the access limit (evidence the
 * viewer cannot read is only a count: its title, body and identifiers are absent from the page text, the markup and the accessibility tree).
 * A material revision then makes the earlier statements not count, the statement history stays visible and the related members get their next action.
 *
 * What this is and is not (decision S7=A): it is an AUTOMATED EXISTENCE CHECK. It asserts that a sentence or a count is there, per role and per
 * screen; it does not read the sentence as a person would. The agent-reader proxy used for SM-C2 so far is a weak substitute for the participants'
 * own confirmation, and this spec is weaker still on meaning. SM-C2 therefore stays a human check: the existing SM-C1/C2 waiver (carried forward)
 * is not replaced or edited by this spec, and real screen-reader speech and the meaning of the Korean sentences are HUMAN CONFIRMATION PENDING for
 * the 14.10 and 13.9 sessions. Nothing here marks a human item as passed.
 *
 * Fixture: one topic per test with accounts made for the test alone (the tracer passwords). The owner and the observer are related members, the
 * consultant is a member who is not related, the outsider is no member. The owner and the observer each hold a private (`Only me`) material that
 * one of their claims cites, so the owner and the observer do NOT see the same evidence: each is limited by the other's material, the consultant
 * by both, and the outsider is refused.
 */
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request } from "@playwright/test";
import {
  agreeOnWording, areaStatus, contextSummary, decisionChangeHeading, decisionPanel, expectDecisionOrder, expectRecheckRole, openDecision, openDisclosure, openEvidence, openTopic,
  openUnderstanding, readyDecision, recordAnchor, recordTail, registerMaterial, routes, run, shownTopicVersion, signIn, summarySection, understanding, workbench,
} from "./support";
import type { AgreedWording, DecisionFixture } from "./support";

const passwords = {
  owner: process.env.TRACER_OWNER_PASSWORD,
  observer: process.env.TRACER_OBSERVER_PASSWORD,
  consultant: process.env.TRACER_CONSULTANT_PASSWORD,
};
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and the three TRACER account passwords");

const ROLES = ["owner", "observer", "consultant"] as const;
type Role = (typeof ROLES)[number];
const SCREENS = ["overview", "evidence", "decision"] as const;
type Screen = (typeof SCREENS)[number];
type ClaimKey = "cond" | "unc" | "peer" | "a" | "b" | "s";
type ObjectionKey = "o1" | "o2" | "o3";
type Secret = { title: string; body: string; id: string };

// The server summary's section codes are shown in English by these titles (crates/web/src/i18n/en.rs) and the catalog sentences around them.
const DISAGREEMENTS = "Disagreements and limits";
const CONDITIONS = "Conditions";
const CLAIM_COUNT = 6;
const objectionLine = (handle: string, claim: string) => `Objection by ${handle} to “${claim}” — under review`;
const countedObjections = (count: number) => `${count} open objection(s) cite evidence you cannot access.`;
const limitSentence = (count: number) => `${count} cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal`;
const areaEvidenceLine = (materials: number, claims: number, hidden: number) => `${materials} materials · ${claims} claims · ${hidden} cited evidence items you cannot access`;
// The Korean catalog sentences of the same devices (crates/web/src/i18n/ko.rs), including the summary's six section titles. The server's item sentences are English in both locales.
const ko = {
  sectionTitles: ["현재 목적", "현재 판단", "핵심 근거", "조건", "이견과 한계", "다음 행동"],
  context: "현재 맥락", areas: "영역별 상태", relations: "방향 있는 관계", conditions: "조건", uncertainty: "불확실성", history: "표명 이력",
  objectionLine: (handle: string, claim: string) => `${handle}의 이의: “${claim}” — 검토 중`,
  counted: (count: number) => `접근할 수 없는 근거를 인용한 열린 이의가 ${count}개 있습니다.`,
  limit: (count: number) => `인용 근거 ${count}개에 접근할 수 없습니다. 독립 검토의 한계이며 반박이 아닙니다.`,
  areaEvidence: (materials: number, claims: number, hidden: number) => `자료 ${materials}개 · 주장 ${claims}개 · 접근할 수 없는 근거 ${hidden}개`,
  viewClaim: (claim: string) => `주장 보기: ${claim}`,
};
const HANGUL = /[가-힣]/;

type Presence = {
  directory: string; unique: string; topic: string;
  handles: Record<Role | "outsider", string>;
  pages: Record<Role, Page>; outsider: Page;
  claims: Record<ClaimKey, string>;
  text: Record<ClaimKey | "condition", string>;
  objections: Record<ObjectionKey, string>;
  secrets: Record<"owner" | "observer", Secret>;
  memo: { id: string; title: string };
  agreed: AgreedWording;
  close: () => Promise<void>;
};

/**
 * Seeds the topic (accounts of this test alone), records the devices through the CLI before anyone signs in, signs the four pages in and takes
 * the related members through understanding and consent on the decision wording (conditions and known uncertainty included).
 */
async function presenceFixture(browser: Browser, label: string): Promise<Presence> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-sm-c2-${label}-`));
  const contexts = await Promise.all([0, 1, 2, 3].map(() => browser.newContext({ viewport: { width: 1440, height: 900 } })));
  const close = async () => {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    const unique = randomUUID();
    const tag = unique.slice(0, 8);
    const handles = { owner: `c2_owner_${tag}`, observer: `c2_observer_${tag}`, consultant: `c2_consult_${tag}`, outsider: `c2_outsider_${tag}` };
    const key = `sm-c2-presence-${label}-${unique}`;
    const seedFixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    seedFixture.accounts = [
      { handle: handles.owner, password_env: "TRACER_OWNER_PASSWORD" },
      { handle: handles.observer, password_env: "TRACER_OBSERVER_PASSWORD" },
      { handle: handles.consultant, password_env: "TRACER_CONSULTANT_PASSWORD" },
      { handle: handles.outsider, password_env: "TRACER_CONSULTANT_PASSWORD" },
    ];
    seedFixture.topics = [{
      key, owner: handles.owner, title: `SM-C2 presence ${label} ${unique}`, purpose: `Keep disagreement, uncertainty and limits visible ${unique}`,
      members: [handles.observer, handles.consultant],
      related: [{ handle: handles.owner, reason: `Owns the pilot scope ${unique}` }, { handle: handles.observer, reason: `Reviews the pilot evidence ${unique}` }],
    }];
    seedFixture.data_processing.approver = handles.owner;
    seedFixture.data_processing.approved_topics = [key];
    const path = join(directory, `${randomUUID()}.json`);
    writeFileSync(path, JSON.stringify(seedFixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);

    const secrets = {
      owner: { title: `Owner only notes ${unique}`, body: `Owner only body ${unique}`, id: "" },
      observer: { title: `Observer only notes ${unique}`, body: `Observer only body ${unique}`, id: "" },
    };
    const privateMaterial = (by: string, secret: Secret) =>
      registerMaterial(directory, topic, by, { filename: "private-notes.md", title: secret.title, body: `# ${secret.body}`, audience: "Only me" }).target_id;
    secrets.owner.id = privateMaterial(handles.owner, secrets.owner);
    secrets.observer.id = privateMaterial(handles.observer, secrets.observer);
    const memo = {
      id: registerMaterial(directory, topic, handles.owner, { filename: "memo.md", title: `Pilot memo ${unique}`, body: "# Pilot memo version one", audience: "Topic members" }).target_id,
      title: `Pilot memo ${unique}`,
    };

    const text = {
      cond: `The rollout window stays open ${unique}`, condition: `Confirm the window with operations ${unique}`,
      unc: `Peak load is not yet measured ${unique}`, peer: `Peak load was measured last year ${unique}`,
      a: `The first private notes support the budget ${unique}`, b: `The second private notes support the schedule ${unique}`,
      s: `The memo describes the pilot ${unique}`,
    };
    const claim = (by: string, body: string, state: string, evidence: { material_id: string; version: number }[] = [], condition: string | null = null) =>
      workbench(directory, topic, by, { RecordClaim: { body, form: "Claim", state, evidence, condition, scope: null, review_result: null } }).target_id;
    const claims = {
      cond: claim(handles.owner, text.cond, "Conditional assumption", [], text.condition),
      unc: claim(handles.owner, text.unc, "Uncertainty"),
      peer: claim(handles.owner, text.peer, "If premise"),
      a: claim(handles.owner, text.a, "If premise", [{ material_id: secrets.owner.id, version: 1 }]),
      b: claim(handles.observer, text.b, "If premise", [{ material_id: secrets.observer.id, version: 1 }]),
      s: claim(handles.owner, text.s, "Uncertainty", [{ material_id: memo.id, version: 1 }]),
    };
    workbench(directory, topic, handles.owner, { RelateClaim: { claim_id: claims.unc, related_claim_id: claims.peer, kind: "Disputes" } });
    const raise = (by: string, claimId: string, reason: string, cited: { material_id: string; version: number } | null) =>
      workbench(directory, topic, by, { RaiseObjection: { claim_id: claimId, version: 1, cited_evidence: cited, reason } }).target_id;
    const objections = {
      o1: raise(handles.observer, claims.cond, `The window is already closing ${unique}`, null),
      o2: raise(handles.owner, claims.a, `The first notes are a draft ${unique}`, { material_id: secrets.owner.id, version: 1 }),
      o3: raise(handles.observer, claims.b, `The second notes are a draft ${unique}`, { material_id: secrets.observer.id, version: 1 }),
    };

    const [owner, observer, consultant, outsider] = await Promise.all(contexts.map(context => context.newPage()));
    const requests: Request[] = [];
    for (const [index, page] of [owner, observer, consultant].entries()) {
      await signIn(page, handles[ROLES[index]], passwords[ROLES[index]]!);
      // Capture the real workbench read request, as the shared decision fixture does.
      const loaded = page.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
      await page.goto(routes.decision(topic));
      requests.push((await loaded).request());
      await readyDecision(page);
    }
    await signIn(outsider, handles.outsider, passwords.consultant!);
    const decision: DecisionFixture = { directory, unique, topic, pages: [owner, observer, consultant], workbenchRequest: requests[0], close };
    const agreed = await agreeOnWording(decision, "Agree");
    return { directory, unique, topic, handles, pages: { owner, observer, consultant }, outsider, claims, text, objections, secrets, memo, agreed, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** What each viewer's permissions let it see of the devices: the objections shown whole, the ones only counted, the claims limited by hidden evidence. */
type View = {
  shown: { key: ObjectionKey; by: string; claim: ClaimKey }[];
  hiddenObjections: ObjectionKey[];
  hiddenClaims: ClaimKey[];
  hidden: Secret[];
  own: Secret | null;
  materials: number;
};

function viewOf(f: Presence, role: Role): View {
  const { handles, secrets } = f;
  const first = { key: "o1", by: handles.observer, claim: "cond" } as const;
  switch (role) {
    // The owner reads its own private material and the shared memo; the observer's material is hidden.
    case "owner": return { shown: [first, { key: "o2", by: handles.owner, claim: "a" }], hiddenObjections: ["o3"], hiddenClaims: ["b"], hidden: [secrets.observer], own: secrets.owner, materials: 2 };
    // The observer reads its own private material and the shared memo; the owner's material is hidden.
    case "observer": return { shown: [first, { key: "o3", by: handles.observer, claim: "b" }], hiddenObjections: ["o2"], hiddenClaims: ["a"], hidden: [secrets.owner], own: secrets.observer, materials: 2 };
    // The consultant is a member who is not related: it reads the shared memo only, both private materials are hidden.
    case "consultant": return { shown: [first], hiddenObjections: ["o2", "o3"], hiddenClaims: ["a", "b"], hidden: [secrets.owner, secrets.observer], own: null, materials: 1 };
  }
}

const visit = (page: Page, screen: Screen, topic: string) =>
  screen === "overview" ? openTopic(page, topic) : screen === "evidence" ? openEvidence(page, topic) : openDecision(page, topic);
/** The path from a summary line to the claim: a link into the evidence area from the overview, an in-page anchor on the evidence and decision areas. */
const claimHref = (screen: Screen, topic: string, claimId: string) =>
  screen === "overview" ? `${routes.evidence(topic)}#${recordAnchor("claim", claimId)}` : `#${recordAnchor("claim", claimId)}`;
const claimCard = (page: Page, claimId: string) => page.locator(`#${recordAnchor("claim", claimId)}`);
const objectionCard = (page: Page, objectionId: string) => page.locator(`#${recordAnchor("objection", objectionId)}`);
const secretNeedles = (secrets: Secret[]) => secrets.flatMap(secret => [secret.title, secret.body, secret.id, recordTail(secret.id)]);

/** None of `needles` is on the page: not in its text, its markup, its title or its accessibility tree (`ariaSnapshot`). */
async function expectAbsent(page: Page, needles: string[]): Promise<void> {
  const surfaces = [await page.locator("body").innerText(), await page.content(), await page.title(), await page.locator("body").ariaSnapshot()];
  for (const surface of surfaces) for (const needle of needles) expect(surface).not.toContain(needle);
}

/**
 * The paths from one summary item to its claims: the summary draws an item as a paragraph followed by one link per claim, as siblings. The nth
 * link after THIS item's paragraph must be the nth claim's, so a claim linked from another item (the uncertainty claim sits in both its own row
 * and the dispute row) never satisfies this one.
 */
async function expectClaimPaths(item: Locator, screen: Screen, f: Presence, claims: ClaimKey[]): Promise<void> {
  for (const [index, claim] of claims.entries()) {
    const link = item.locator(`xpath=following-sibling::a[${index + 1}]`);
    await expect(link).toHaveText(`View claim: ${f.text[claim]}`);
    await expect(link).toHaveAttribute("href", claimHref(screen, f.topic, f.claims[claim]));
  }
}

async function expectObjections(page: Page, f: Presence, role: Role, screen: Screen): Promise<void> {
  const view = viewOf(f, role);
  const section = summarySection(page, DISAGREEMENTS);
  const lines = section.getByText(/^Objection by /);
  await expect(lines).toHaveCount(view.shown.length);
  expect((await lines.allInnerTexts()).sort()).toEqual(view.shown.map(item => objectionLine(item.by, f.text[item.claim])).sort());
  for (const item of view.shown) await expectClaimPaths(section.getByText(objectionLine(item.by, f.text[item.claim]), { exact: true }), screen, f, [item.claim]);
  // The objections that cite evidence the viewer cannot access are only counted: no line, no link, no claim of theirs in this section.
  await expect(section.getByText(countedObjections(view.hiddenObjections.length), { exact: true })).toBeVisible();
  const concealed = view.hiddenClaims;
  for (const claim of concealed) await expect(section).not.toContainText(f.text[claim]);
  for (const surface of [await section.evaluate(element => element.outerHTML), await section.ariaSnapshot()]) {
    for (const claim of concealed) expect(surface).not.toContain(recordAnchor("claim", f.claims[claim]));
  }
  if (screen !== "evidence") return;
  // The evidence area: the objection of the claim stays on its card; one that cites hidden evidence says only that it does.
  await expect(objectionCard(page, f.objections.o1)).toContainText(`Raised by ${f.handles.observer}`);
  for (const item of view.shown) await expect(objectionCard(page, f.objections[item.key])).not.toContainText(limitSentence(1));
  for (const key of view.hiddenObjections) await expect(objectionCard(page, f.objections[key])).toContainText(limitSentence(1));
}

async function expectDisputes(page: Page, f: Presence, _role: Role, screen: Screen): Promise<void> {
  const section = summarySection(page, DISAGREEMENTS);
  const dispute = section.getByText(`${f.text.unc} disputes ${f.text.peer} — unresolved`, { exact: true });
  await expect(dispute).toBeVisible();
  await expectClaimPaths(dispute, screen, f, ["unc", "peer"]);
  // `Disputes` is not an objection: no objection line is about either claim of the relation, and neither claim carries an objection.
  const objectionLines = section.getByText(/^Objection by /);
  await expect(objectionLines.filter({ hasText: f.text.unc })).toHaveCount(0);
  await expect(objectionLines.filter({ hasText: f.text.peer })).toHaveCount(0);
  if (screen !== "evidence") return;
  const relation = page.getByRole("region", { name: "Directed relations", exact: true }).getByRole("listitem").filter({ hasText: f.text.unc });
  await expect(relation).toHaveText(`${f.text.unc} Disputes ${f.text.peer} · unresolved`);
  for (const claim of ["unc", "peer"] as const) await expect(claimCard(page, f.claims[claim]).getByRole("article")).toHaveCount(0);
}

async function expectConditions(page: Page, f: Presence, _role: Role, screen: Screen): Promise<void> {
  const section = summarySection(page, CONDITIONS);
  const item = section.getByText(`${f.text.cond} — Conditional assumption (unverified); condition: ${f.text.condition}`, { exact: true });
  await expect(item).toBeVisible();
  await expectClaimPaths(item, screen, f, ["cond"]);
  // The card's own row only: the review-history disclosure inside the card repeats the condition by design.
  if (screen === "evidence") await expect(claimCard(page, f.claims.cond).locator("p.claim-record__row").getByText(`Condition: ${f.text.condition}`, { exact: true })).toBeVisible();
  if (screen === "decision") await expectWordingContext(page, f.agreed.conditions, "Conditions");
}

async function expectUncertainty(page: Page, f: Presence, _role: Role, screen: Screen): Promise<void> {
  const section = summarySection(page, DISAGREEMENTS);
  const item = section.getByText(`${f.text.unc} — Uncertainty`, { exact: true });
  await expect(item).toBeVisible();
  await expectClaimPaths(item, screen, f, ["unc"]);
  if (screen === "evidence") await expect(claimCard(page, f.claims.unc)).toContainText("Uncertainty");
  if (screen === "decision") await expectWordingContext(page, f.agreed.uncertainty, "Uncertainty");
}

/** The decision wording's conditions or known uncertainty is in the decision body, under its own heading. */
async function expectWordingContext(page: Page, sentence: string, heading: string): Promise<void> {
  const line = decisionPanel(page).getByText(sentence, { exact: true }).first();
  await expect(line).toBeVisible();
  await expect(line.locator("xpath=preceding-sibling::h3[1]")).toHaveText(heading);
}

async function expectAccessLimit(page: Page, f: Presence, role: Role, screen: Screen): Promise<void> {
  const view = viewOf(f, role);
  const count = view.hidden.length;
  await expect(summarySection(page, DISAGREEMENTS).getByText(limitSentence(count), { exact: true })).toBeVisible();
  if (screen === "overview") {
    const status = areaStatus(page);
    await expect(status.getByText(areaEvidenceLine(view.materials, CLAIM_COUNT, count), { exact: true })).toBeVisible();
    await expect(status.getByRole("link", { name: "Open Evidence and claims", exact: true })).toHaveAttribute("href", routes.evidence(f.topic));
  }
  if (screen === "evidence") {
    for (const claim of view.hiddenClaims) await expect(claimCard(page, f.claims[claim]).getByText(limitSentence(1), { exact: true }).first()).toBeVisible();
    for (const claim of ["cond", "unc", "peer", "a", "b", "s"] as const) {
      if (!view.hiddenClaims.includes(claim)) await expect(claimCard(page, f.claims[claim])).not.toContainText(limitSentence(1));
    }
    // The viewer's own private material is a record on its page; the hidden materials are not there at all, not even as a heading.
    if (view.own) await expect(page.getByRole("heading", { name: view.own.title, exact: true })).toBeVisible();
    for (const secret of view.hidden) await expect(page.getByRole("heading", { name: secret.title, exact: true })).toHaveCount(0);
  }
  // Hidden evidence only as a count: title, body and identifiers are in no surface.
  await expectAbsent(page, secretNeedles(view.hidden));
}

const DEVICES = [
  ["open objection", expectObjections],
  ["Disputes", expectDisputes],
  ["conditions", expectConditions],
  ["uncertainty", expectUncertainty],
  ["access limit", expectAccessLimit],
] as const;

test("SM-C2 existence matrix: each role sees what its permissions allow of the five devices on the overview, evidence and decision screens", async ({ browser }) => {
  test.setTimeout(240_000);
  const f = await presenceFixture(browser, "matrix");
  try {
    for (const role of ROLES) {
      const page = f.pages[role];
      for (const screen of SCREENS) {
        await visit(page, screen, f.topic);
        for (const [device, check] of DEVICES) await test.step(`${role} · ${screen} · ${device}`, () => check(page, f, role, screen));
      }
    }
    // A non-member is refused on every screen that carries the devices, and the refusal names nothing of the topic.
    const everything = [
      ...secretNeedles([f.secrets.owner, f.secrets.observer]), f.topic, f.unique, ...Object.values(f.text), f.agreed.wording, f.agreed.conditions, f.agreed.uncertainty,
    ];
    for (const screen of SCREENS) {
      await test.step(`outsider · ${screen} · refused`, async () => {
        await (screen === "overview" ? openTopic(f.outsider, f.topic, null) : screen === "evidence" ? openEvidence(f.outsider, f.topic, null) : openDecision(f.outsider, f.topic, null));
        await expect(f.outsider.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
        await expect(contextSummary(f.outsider)).toHaveCount(0);
        await expectAbsent(f.outsider, everything);
      });
    }
  } finally {
    await f.close();
  }
});

test("SM-C2 state and history after a change: a material revision makes the earlier statements not count, the history stays and the related members are told what to do", async ({ browser }) => {
  test.setTimeout(240_000);
  const f = await presenceFixture(browser, "change");
  try {
    const before = await shownTopicVersion(decisionPanel(f.pages.owner));
    const reason = `The pilot now excludes irreversible operations ${f.unique}`;
    workbench(f.directory, f.topic, f.handles.owner, { ReviseMaterial: { material_id: f.memo.id, version: 1, filename: "memo.md", body: `# Pilot memo version two ${f.unique}`, reason } });
    const current = before + 1;
    for (const role of ROLES) {
      const page = f.pages[role];
      await test.step(`${role} · decision · earlier statements do not count, history visible`, async () => {
        await openDecision(page, f.topic);
        expect(await shownTopicVersion(decisionPanel(page))).toBe(current);
        await expect(decisionPanel(page).getByRole("heading", { name: decisionChangeHeading(current), exact: true })).toBeVisible();
        await expect(decisionPanel(page)).toContainText(reason);
        await expect(decisionPanel(page)).toContainText(f.memo.title);
        await expect(decisionPanel(page).getByText(`Statements recorded at earlier topic versions remain as records of those versions and do not count at Topic v${current}.`, { exact: true })).toBeVisible();
        for (const handle of [f.handles.owner, f.handles.observer]) {
          await expect(decisionPanel(page).getByRole("row").filter({ hasText: handle })).toContainText(`Not stated at Topic v${current} (earlier: Agree (v1) at Topic v${before})`);
        }
        const history = await openDisclosure(decisionPanel(page), "Statement history");
        for (const handle of [f.handles.owner, f.handles.observer]) await expect(history).toContainText(`${handle}: Agree (v1)`);
      });
      if (role === "consultant") {
        await test.step("consultant · next action: no statement action, only the understanding re-check", async () => {
          // A member who is not related cannot state on the decision (the panel says so and offers no in-place statement step), but its understanding is
          // not aligned at the new version, so the banner offers the one `Re-check now` as the link to the understanding area (AgreeNeeds::of in agreement_forms.rs
          // does not depend on being related).
          await expect(decisionPanel(page).getByText("Only related members can propose wording or state on this decision.", { exact: true })).toBeVisible();
          await expectRecheckRole(page, "link");
          await expect(decisionPanel(page).getByRole("button", { name: "Re-check now", exact: true })).toHaveCount(0);
        });
        continue;
      }
      await test.step(`${role} · next action`, async () => {
        // The related members: the decision area leads with the change banner and its one `Re-check now` (a link while the understanding step is due).
        await expectDecisionOrder(page, decisionChangeHeading(current));
        await openUnderstanding(page, f.topic);
        await expect(understanding(page)).toContainText(`No longer current: “${f.memo.title}” changed from v1 to v2 at Topic v${current}. Reason: ${reason}.`);
        await expect(understanding(page)).toContainText(`Check your understanding again at Topic v${current}; only this topic's key questions need re-checking.`);
      });
    }
    for (const role of ROLES) {
      await test.step(`${role} · evidence · the claim that cites the revised material is not current`, async () => {
        const page = f.pages[role];
        await openEvidence(page, f.topic);
        const dependent = claimCard(page, f.claims.s);
        await expect(dependent).toContainText(`${f.memo.title} v1 (now v2)`);
        await expect(dependent).toContainText("Not current: cited evidence changed after this claim was recorded. Review needed.");
        for (const claim of ["cond", "unc", "peer"] as const) await expect(claimCard(page, f.claims[claim])).not.toContainText("Not current:");
      });
    }
    // The outsider is still refused after the revision and learns nothing of it.
    for (const screen of SCREENS) {
      await test.step(`outsider · ${screen} · still refused after the change`, async () => {
        await (screen === "overview" ? openTopic(f.outsider, f.topic, null) : screen === "evidence" ? openEvidence(f.outsider, f.topic, null) : openDecision(f.outsider, f.topic, null));
        await expect(f.outsider.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
        await expectAbsent(f.outsider, [reason, f.memo.title, f.memo.id, f.topic, f.unique, decisionChangeHeading(current), "Statement history", "Not stated at"]);
      });
    }
  } finally {
    await f.close();
  }
});

test("SM-C2 Korean presence: the Korean sentences of the devices are present (their meaning is not read here)", async ({ browser }) => {
  test.setTimeout(240_000);
  const f = await presenceFixture(browser, "ko");
  try {
    for (const role of ROLES) {
      const page = f.pages[role];
      const view = viewOf(f, role);
      const count = view.hidden.length;
      await page.context().addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
      for (const screen of SCREENS) {
        await visit(page, screen, f.topic);
        await expect(page.locator("html")).toHaveAttribute("lang", "ko");
        const summary = contextSummary(page);
        await test.step(`${role} · ${screen} · summary and open objection`, async () => {
          await expect(summary.getByRole("heading", { level: 2, name: ko.context, exact: true })).toBeVisible();
          // The fixture's conditions, dispute and conditional assumption make every middle section non-empty or shown, so all six titles are drawn.
          for (const title of ko.sectionTitles) await expect(summary.getByRole("heading", { level: 3, name: title, exact: true })).toBeVisible();
          for (const item of view.shown) {
            await expect(summary.getByText(ko.objectionLine(item.by, f.text[item.claim]), { exact: true })).toBeVisible();
            await expect(summary.getByRole("link", { name: ko.viewClaim(f.text[item.claim]), exact: true }).first()).toBeVisible();
          }
          await expect(summary.getByText(ko.counted(view.hiddenObjections.length), { exact: true })).toBeVisible();
        });
        // The summary's six section titles are Korean (chosen from a closed code); its items (claims, disputes, conditions, uncertainty, the
        // access-limit line) are still the server's English sentences: only that they are present is asserted, by the markers of this fixture,
        // never their language or meaning.
        await test.step(`${role} · ${screen} · Disputes, conditions and uncertainty are present`, async () => {
          await expect(summary.locator("p").filter({ hasText: f.text.unc }).filter({ hasText: f.text.peer }).first()).toBeVisible();
          await expect(summary.locator("p").filter({ hasText: f.text.condition }).first()).toBeVisible();
          // The standalone uncertainty item is its own paragraph: it names the claim and, unlike the dispute row, not the peer claim.
          await expect(summary.locator("p").filter({ hasText: f.text.unc }).filter({ hasNotText: f.text.peer })).toHaveCount(1);
        });
        if (screen === "overview") {
          await test.step(`${role} · overview · access limit in the areas line`, async () => {
            await expect(areaStatus(page).getByRole("heading", { level: 2, name: ko.areas, exact: true })).toBeVisible();
            await expect(areaStatus(page).getByText(ko.areaEvidence(view.materials, CLAIM_COUNT, count), { exact: true })).toBeVisible();
          });
        }
        if (screen === "evidence") {
          await test.step(`${role} · evidence · access limit on the cards, relation and objection`, async () => {
            for (const claim of view.hiddenClaims) await expect(claimCard(page, f.claims[claim]).getByText(ko.limit(1), { exact: true }).first()).toBeVisible();
            for (const key of view.hiddenObjections) await expect(objectionCard(page, f.objections[key])).toContainText(ko.limit(1));
            await expect(objectionCard(page, f.objections.o1)).toContainText(`제기: ${f.handles.observer}`);
            const relations = page.getByRole("region", { name: ko.relations, exact: true });
            await expect(relations.getByRole("listitem").filter({ hasText: f.text.unc })).toContainText(f.text.peer);
            await expect(claimCard(page, f.claims.cond).locator("p.claim-record__row").getByText(`${ko.conditions}: ${f.text.condition}`, { exact: true })).toBeVisible();
          });
        }
        if (screen === "decision") {
          await test.step(`${role} · decision · the wording's conditions and uncertainty and the statement history`, async () => {
            for (const [sentence, heading] of [[f.agreed.conditions, ko.conditions], [f.agreed.uncertainty, ko.uncertainty]] as const) {
              const line = decisionPanel(page).getByText(sentence, { exact: true }).first();
              await expect(line).toBeVisible();
              await expect(line.locator("xpath=preceding-sibling::h3[1]")).toHaveText(heading);
              await expect(line.locator("xpath=preceding-sibling::h3[1]")).toHaveText(HANGUL);
            }
            await expect(decisionPanel(page).getByText(ko.history, { exact: true })).toBeVisible();
          });
        }
      }
    }
  } finally {
    await f.close();
  }
});
