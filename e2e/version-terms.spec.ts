import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import {
  contextHeader, decisionCommit, decisionPanel, form, goToArea, homeTopicCard, openDecision, openEvidence, openHome, readAgainReflected, recordAnchor, routes, run, signIn,
  submitForm, topicCommit, understanding, workbench,
} from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

/** What each display language says for the version terms (crates/web/src/i18n/en.rs and ko.rs): the header's versions and lead-in, the decision heading and the material's meta line. */
const speech = {
  en: {
    versions: /^Purpose v(\d+) · Topic v(\d+)$/, lead: "Versions:", topic: (t: number) => `Topic v${t}`,
    heading: (wording: number, topic: number) => `Decision wording v${wording} · Topic v${topic}`, material: (version: number) => ` · Version ${version} · `,
    gloss: {
      "topic purpose": "Purpose v is the version of this topic's purpose; Topic v is the version of the whole topic, which advances when the topic's shared context changes.",
      topic: "Topic v is the version of the whole topic; it advances when the topic's shared context changes.",
      wording: "Decision wording v is the version of a decision's wording; it advances each time the wording is revised.",
      material: "A material's version number, shown as Version N or as v after its title, advances each time a new version of that material is registered.",
    },
  },
  ko: {
    versions: /^목적 v(\d+) · 사안 v(\d+)$/, lead: "버전:", topic: (t: number) => `맥락 v${t}`,
    heading: (wording: number, topic: number) => `결정 문구 v${wording} · 맥락 v${topic}`, material: (version: number) => ` · 버전 ${version} · `,
    gloss: {
      "topic purpose": "목적 v는 이 사안의 목적 버전이고, 사안 v는 사안 전체의 버전으로 사안의 공유 맥락이 바뀔 때 올라갑니다.",
      topic: "맥락 v는 맥락 전체의 버전으로, 공유 맥락이 바뀔 때 올라갑니다.",
      wording: "결정 문구 v는 결정 문구의 버전으로, 문구를 고칠 때마다 올라갑니다.",
      material: "자료의 버전 숫자는 '버전 N' 또는 제목 뒤의 v로 표시되며, 그 자료의 새 버전을 등록할 때마다 올라갑니다.",
    },
  },
} as const;
type Locale = keyof typeof speech;

/**
 * A topic whose owner is an account made for this test alone (own handle, the tracer owner password): the attention items its changes raise
 * reach no account another spec reads, so the shared tracer accounts' home lists stay as the other specs expect. The purpose is revised three
 * times (purpose v4) and the one material twice (version 3), so that with the wording at v2 (made on the screen) the topic's own version is a
 * fourth, different number.
 */
function seedTermsTopic(directory: string, unique: string, label: string) {
  const tag = unique.slice(0, 8);
  const ownerHandle = `terms_owner_${tag}`;
  const observerHandle = `terms_observer_${tag}`;
  const key = `version-terms-${label}-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{ key, owner: ownerHandle, title: `Version terms ${label} ${unique}`, purpose: `Tell version numbers apart ${unique}`, members: [observerHandle], related: [{ handle: ownerHandle, reason: `Owns the terms ${unique}` }] }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  const title = `Version terms ${label} ${unique}`;
  return { topic, title, ownerHandle };
}

/** Revises the purpose three times and registers one material and revises it twice, as `owner`; returns the material's id. */
function reviseTopic(directory: string, topic: string, owner: string, unique: string): string {
  for (const version of [1, 2, 3]) {
    workbench(directory, topic, owner, { RevisePurpose: { purpose_version: version, purpose: `Purpose ${version + 1} ${unique}`, reason: `Narrower ${version + 1} ${unique}` } });
  }
  const material = workbench(directory, topic, owner, {
    RegisterMaterial: { filename: "source.md", title: `Terms memo ${unique}`, body: "# Terms memo", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null },
  }).target_id;
  for (const version of [1, 2]) {
    workbench(directory, topic, owner, { ReviseMaterial: { material_id: material, version, filename: "source.md", body: `# Terms memo v${version + 1}`, reason: `Revised ${version + 1} ${unique}` } });
  }
  return material;
}

/** The versions span of the context header, and its numbers read as the viewer's language writes them. */
const versionsSpan = (page: Page) => contextHeader(page).locator(":scope > p.context-header__meta > span.context-header__versions");
async function headerNumbers(page: Page, locale: Locale): Promise<{ purpose: number; topic: number }> {
  const found = speech[locale].versions.exec(await versionsSpan(page).innerText());
  if (!found) throw new Error(`The header's versions do not read as ${locale} versions`);
  return { purpose: Number(found[1]), topic: Number(found[2]) };
}

/** The glosses of one version kind inside `scope`: the elements whose `data-gloss` is exactly `kind`. */
const glossOf = (scope: Locator | Page, kind: string) => scope.locator(`p[data-gloss="${kind}"]`);

type Kind = keyof (typeof speech)["en"]["gloss"];
/**
 * The screen shows exactly the glosses of `kinds`, each once and word for word in `locale`; no other kind's sentence is on it, and no sentence of
 * the other language is.
 */
async function expectGlosses(page: Page, locale: Locale, kinds: Kind[]) {
  const other: Locale = locale === "en" ? "ko" : "en";
  for (const kind of Object.keys(speech[locale].gloss) as Kind[]) {
    const here = page.getByText(speech[locale].gloss[kind], { exact: true });
    if (kinds.includes(kind)) {
      await expect(glossOf(page, kind)).toHaveCount(1);
      await expect(glossOf(page, kind)).toHaveText(speech[locale].gloss[kind]);
      await expect(here).toHaveCount(1);
    } else await expect(here).toHaveCount(0);
    await expect(page.getByText(speech[other].gloss[kind], { exact: true })).toHaveCount(0);
  }
}

/** The decision wording is proposed and then revised once on the screen, as the owner: wording v2 (English labels; the page is still English). */
async function writeDecision(page: Page, topic: string, unique: string) {
  // As consensus.spec.ts: open the decision area, add the key question on the understanding area, come back and read the agreement again.
  await openDecision(page, topic);
  await goToArea(page, "understanding");
  const add = await form(understanding(page), "Add key question");
  await add.getByLabel("Key question", { exact: true }).fill(`What does the pilot include ${unique}?`);
  await submitForm(page, add, "Add key question", decisionCommit("understanding"));
  await goToArea(page, "decision");
  await readAgainReflected(page, decisionPanel(page), "read_topic_agreement_reflected");
  const propose = await form(decisionPanel(page), "Propose decision wording");
  await propose.getByLabel("Decision wording", { exact: true }).fill(`Run a two-team pilot ${unique}`);
  await submitForm(page, propose, "Propose decision wording", topicCommit("agreement"));
  const revise = await form(decisionPanel(page), "Revise wording");
  await revise.getByLabel("Decision wording", { exact: true }).fill(`Run a reversible two-team pilot ${unique}`);
  await revise.getByLabel("Reason for revision", { exact: true }).fill(`Say that every step is reversible ${unique}`);
  await submitForm(page, revise, "Revise wording", topicCommit("agreement"));
}

/**
 * The four numbers on their own screens in `locale`: purpose v4 and the topic's version in the header (text unchanged), the topic's number on its
 * home card, wording v2 in the decision heading, material version 3 on the material's record; the numbers all differ, and each screen has its
 * gloss once for its kind (the header's once for topic and purpose together) and never one per row.
 */
async function expectFourNumbers(page: Page, locale: Locale, topic: string, title: string, material: string) {
  const say = speech[locale];

  await openDecision(page, topic);
  await expect(page.locator("html")).toHaveAttribute("lang", locale);
  await expect(versionsSpan(page)).toHaveText(say.versions);
  const { purpose, topic: topicVersion } = await headerNumbers(page, locale);
  expect(purpose).toBe(4);
  const wording = 2;
  const header = glossOf(contextHeader(page), "topic purpose");
  await expect(header).toHaveCount(1);
  await expect(header).toHaveAttribute("id", "context-version-gloss");
  await expect(page.locator("#context-version-gloss")).toHaveCount(1);
  await expect(decisionPanel(page).getByRole("heading", { name: say.heading(wording, topicVersion), exact: true })).toBeVisible();
  // One wording gloss for the screen however many wording headings it has (the current wording and its history); the header's gloss is a different kind.
  await expectGlosses(page, locale, ["topic purpose", "wording"]);

  await openEvidence(page, topic);
  await expect(versionsSpan(page)).toHaveText(say.versions);
  expect(await headerNumbers(page, locale)).toEqual({ purpose, topic: topicVersion });
  const record = page.locator(`#${recordAnchor("material", material)}`);
  await expect(record).toContainText(say.material(3));
  await expect(record.getByText(`Terms memo`, { exact: false }).first()).toBeVisible();
  await expectGlosses(page, locale, ["topic purpose", "material"]);

  await openHome(page);
  await expectGlosses(page, locale, ["topic"]);
  await expect(homeTopicCard(page, title)).toContainText(say.topic(topicVersion));

  // Four different numbers, each next to its own target and none a copy of another.
  expect(new Set([purpose, topicVersion, wording, 3]).size).toBe(4);
}

test("four different version numbers keep their targets, with one plain-language gloss per kind on each screen, in English and Korean", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-version-terms-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedTermsTopic(directory, unique, "numbers");
    const material = reviseTopic(directory, seeded.topic, seeded.ownerHandle, unique);

    const page = await context.newPage();
    await signIn(page, seeded.ownerHandle, ownerPassword!);
    await writeDecision(page, seeded.topic, unique);
    await expectFourNumbers(page, "en", seeded.topic, seeded.title, material);

    await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
    await expectFourNumbers(page, "ko", seeded.topic, seeded.title, material);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/**
 * The header's accessibility tree in `locale` with the topic's facts read: the area's name, the visually hidden lead-in and the versions are three
 * separate children of the meta line, in that order, and the tree reads them in that order; the lead-in and the versions are not hidden from it.
 */
async function expectBoundary(page: Page, locale: Locale, topic: string) {
  const say = speech[locale];
  await openEvidence(page, topic);
  await expect(page.locator("html")).toHaveAttribute("lang", locale);
  const meta = contextHeader(page).locator(":scope > p.context-header__meta");
  await expect(meta.locator(":scope > *")).toHaveCount(3);
  const [area, lead, versions] = [meta.locator(":scope > *").nth(0), meta.locator(":scope > *").nth(1), meta.locator(":scope > *").nth(2)];
  await expect(lead).toHaveClass(/(?:^|\s)visually-hidden(?:\s|$)/);
  await expect(lead).toHaveText(say.lead);
  await expect(versions).toHaveClass(/(?:^|\s)context-header__versions(?:\s|$)/);
  await expect(versions).toHaveText(say.versions);
  for (const part of [area, lead, versions]) await expect(part).not.toHaveAttribute("aria-hidden", /.*/);
  const areaText = (await area.innerText()).trim();
  expect(areaText.length).toBeGreaterThan(0);
  expect(areaText).not.toContain(say.lead);
  expect((await versions.innerText()).includes(say.lead)).toBe(false);

  const tree = await meta.ariaSnapshot();
  const at = (text: string) => tree.indexOf(text);
  expect(at(areaText), tree).toBeGreaterThanOrEqual(0);
  expect(at(say.lead), tree).toBeGreaterThan(at(areaText));
  const versionsText = (await versions.innerText()).trim();
  expect(at(versionsText), tree).toBeGreaterThan(at(say.lead));

  // The gloss line stands right below the title block, before the purpose.
  await expect(glossOf(page, "topic purpose")).toHaveCount(1);
  const order = await contextHeader(page).evaluate(header => [...header.children].map(child => child.id || child.tagName.toLowerCase()));
  expect(order.indexOf("context-version-gloss")).toBeGreaterThan(order.indexOf("h1"));
  expect(order.indexOf("context-purpose")).toBeGreaterThan(order.indexOf("context-version-gloss"));
}

/**
 * The header while the topic's facts are not read (the frame's read is refused): the title and the area's name only, with no versions, no
 * lead-in and no gloss. The refusal is counted so that the check is made after the read was tried.
 */
async function expectNoFacts(page: Page, locale: Locale, topic: string) {
  const say = speech[locale];
  let refused = 0;
  await page.route("**/*load_topic_ai_reflected*", route => { refused += 1; return route.abort("failed"); });
  try {
    await page.goto(routes.evidence(topic));
    const header = contextHeader(page);
    await expect(header.getByRole("heading", { level: 1 })).toBeVisible();
    await expect.poll(() => refused).toBeGreaterThan(0);
    await expect(page.locator("html")).toHaveAttribute("lang", locale);
    const meta = header.locator(":scope > p.context-header__meta");
    await expect(meta.locator(":scope > *")).toHaveCount(1);
    await expect(header.locator(".context-header__versions")).toHaveCount(0);
    await expect(header.locator(".visually-hidden").filter({ hasText: say.lead })).toHaveCount(0);
    await expect(header.getByText(say.lead)).toHaveCount(0);
    await expect(header.locator("#context-version-gloss, [data-gloss]")).toHaveCount(0);
    expect(await meta.ariaSnapshot()).not.toContain(say.lead);
  } finally {
    await page.unroute("**/*load_topic_ai_reflected*");
  }
}

test("the header's accessibility tree separates the area from the versions with a hidden lead-in only when the facts are read, in English and Korean", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-version-terms-header-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedTermsTopic(directory, unique, "header");
    const page = await context.newPage();
    await signIn(page, seeded.ownerHandle, ownerPassword!);

    await expectBoundary(page, "en", seeded.topic);
    await expectNoFacts(page, "en", seeded.topic);

    await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
    await expectBoundary(page, "ko", seeded.topic);
    await expectNoFacts(page, "ko", seeded.topic);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
