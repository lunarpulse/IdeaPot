import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import { form, materialAction, materialBody, materialName, noLeaks, openEvidence, recordAnchor, run, signIn, versionReason, workbench } from "./support";
import type { MaterialRef } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

/** The four per-material controls' visible labels in English and Korean (the visible text never changes; only the accessible name carries the title). */
const labels = {
  en: { open: "Open material", close: "Close material", revise: "Register a new version", withdraw: "Withdraw this material", reason: "Reason for new version" },
  ko: { open: "자료 열기", close: "자료 닫기", revise: "새 버전 등록하기", withdraw: "이 자료 철회하기", reason: "새 버전의 이유" },
} as const;

/**
 * A topic whose owner and member are accounts made for this test alone (own handles, the tracer passwords): the materials' attention items then
 * reach no account another spec reads, so the shared tracer accounts' home lists stay as the other specs expect.
 */
function seedNamesTopic(directory: string, unique: string, label: string) {
  const tag = unique.slice(0, 8);
  const ownerHandle = `names_owner_${tag}`;
  const observerHandle = `names_observer_${tag}`;
  const key = `material-names-${label}-${unique}`;
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.accounts = [{ handle: ownerHandle, password_env: "TRACER_OWNER_PASSWORD" }, { handle: observerHandle, password_env: "TRACER_OBSERVER_PASSWORD" }];
  fixture.topics = [{ key, owner: ownerHandle, title: `Material names ${label} ${unique}`, purpose: `Tell materials apart ${unique}`, members: [observerHandle], related: [] }];
  fixture.data_processing.approver = ownerHandle;
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!topic) throw new Error(`Seed CLI omitted topic ${key}`);
  const material = (as: string, title: string, audience: "Topic members" | "Only me") =>
    workbench(directory, topic, as, { RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience, original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
  return { topic, ownerHandle, observerHandle, material };
}

const recordOf = (page: Page, id: string) => page.locator(`#${recordAnchor("material", id)}`);

/**
 * The positions `n` (of `of`) the Open material controls of `records` carry for `title`, in the order of `records`: each record has exactly one
 * control whose exact accessible name ends ` (n of m)` (the list order is the page's, so the test reads the positions instead of assuming them).
 */
async function positions(records: Locator[], title: string, of: number, locale: "en" | "ko"): Promise<number[]> {
  const found: number[] = [];
  for (const record of records) {
    const candidates = Array.from({ length: of }, (_, index) => materialAction(record, labels[locale].open, { title, position: { n: index + 1, of } }, locale));
    await expect(candidates.reduce((all, one) => all.or(one))).toHaveCount(1);
    const own: number[] = [];
    for (const [index, candidate] of candidates.entries()) if ((await candidate.count()) === 1) own.push(index + 1);
    expect(own).toHaveLength(1);
    found.push(own[0]);
  }
  return found;
}

test("per-material controls name their material, with a position only for a title the viewer sees more than once", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-names-en-"));
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedNamesTopic(directory, unique, "en");
    const alpha = `Alpha memo ${unique}`;
    const beta = `Beta brief ${unique}`;
    const spec = `Shared spec ${unique}`;
    const hiddenTitle = `Hidden notes ${unique}`;
    const alphaId = seeded.material(seeded.ownerHandle, alpha, "Topic members");
    const betaId = seeded.material(seeded.ownerHandle, beta, "Topic members");
    const specOne = seeded.material(seeded.ownerHandle, spec, "Topic members");
    const specTwo = seeded.material(seeded.ownerHandle, spec, "Topic members");
    // The observer's Only-me materials: one with the duplicated title, one with a title nobody else can see.
    const observerSpec = seeded.material(seeded.observerHandle, spec, "Only me");
    seeded.material(seeded.observerHandle, hiddenTitle, "Only me");

    const owner = await ownerContext.newPage();
    await signIn(owner, seeded.ownerHandle, ownerPassword!);
    await openEvidence(owner, seeded.topic);
    const ownerAlpha = recordOf(owner, alphaId);
    const ownerBeta = recordOf(owner, betaId);
    const ownerSpecs = [recordOf(owner, specOne), recordOf(owner, specTwo)];

    // Two distinct titles: the exact role and name finds the intended material's control and no other; the visible text is the plain label.
    const openAlpha = materialAction(owner, "Open material", { title: alpha });
    await expect(openAlpha).toHaveCount(1);
    await expect(ownerAlpha.getByRole("button", { name: materialName("Open material", { title: alpha }), exact: true })).toHaveCount(1);
    await expect(ownerBeta.getByRole("button", { name: materialName("Open material", { title: alpha }), exact: true })).toHaveCount(0);
    await expect(materialAction(owner, "Open material", { title: beta })).toHaveCount(1);
    await expect(openAlpha).toHaveText("Open material");
    for (const [label, title] of [["Register a new version", alpha], ["Withdraw this material", alpha], ["Register a new version", beta], ["Withdraw this material", beta]] as const) {
      const control = materialAction(owner, label, { title });
      await expect(control).toHaveCount(1);
      await expect(control).toHaveText(label);
    }

    // Acting on Alpha's control opens only Alpha; the same button then reads Close.
    await openAlpha.click();
    await expect(materialBody(ownerAlpha)).toHaveText(`# ${alpha}`);
    await expect(materialBody(ownerBeta)).toHaveCount(0);
    await expect(materialAction(ownerAlpha, "Close material", { title: alpha })).toHaveCount(1);
    await expect(openAlpha).toHaveCount(0);
    await expect(materialAction(owner, "Open material", { title: beta })).toHaveCount(1);
    await materialAction(ownerAlpha, "Close material", { title: alpha }).click();
    await expect(openAlpha).toHaveCount(1);

    // Opening Beta's withdrawal form changes only Beta's toggle; its reason field is named for Beta and the new-version reason for Alpha.
    await form(ownerBeta, "Withdraw material", { title: beta });
    await expect(materialAction(ownerBeta, "Withdraw this material", { title: beta })).toHaveAttribute("aria-expanded", "true");
    await expect(materialAction(ownerAlpha, "Withdraw this material", { title: alpha })).toHaveAttribute("aria-expanded", "false");
    const revision = await form(ownerAlpha, "Register new version", { title: alpha });
    await expect(versionReason(revision, { title: alpha })).toBeVisible();
    await expect(versionReason(owner, { title: alpha })).toHaveCount(1);
    // A closed form stays drawn but `hidden`: Beta's field exists and is not offered, only Alpha's open form shows one.
    await expect(versionReason(owner, { title: beta })).toBeHidden();
    await expect(revision.locator("label", { hasText: "Reason for new version" })).toBeVisible();
    await versionReason(revision, { title: alpha }).fill("Only the Alpha field takes this");
    await expect(versionReason(revision, { title: alpha })).toHaveValue("Only the Alpha field takes this");

    // The same title twice: the names differ by the position among the viewer's visible materials of that title; the viewer's hidden one does not count.
    expect((await positions(ownerSpecs, spec, 2, "en")).sort()).toEqual([1, 2]);
    await expect(materialAction(owner, "Open material", { title: spec })).toHaveCount(0);
    await expect(materialAction(owner, "Open material", { title: spec, position: { n: 3, of: 3 } })).toHaveCount(0);
    for (const label of ["Register a new version", "Withdraw this material"] as const) {
      const named = await Promise.all(ownerSpecs.map(async record => {
        const found: number[] = [];
        for (const n of [1, 2]) if ((await materialAction(record, label, { title: spec, position: { n, of: 2 } }).count()) === 1) found.push(n);
        return found;
      }));
      expect(named.map(found => found.length)).toEqual([1, 1]);
      expect(named.flat().sort()).toEqual([1, 2]);
    }
    // A title the owner cannot see is in no text, attribute or accessible name on any area.
    await noLeaks(owner, [hiddenTitle]);
    await expect(owner.locator(`[aria-label*="${hiddenTitle}"]`)).toHaveCount(0);

    // A viewer without permission: Open material is named, Register a new version and Withdraw this material are absent, and the observer's own duplicate counts three.
    const observer = await observerContext.newPage();
    await signIn(observer, seeded.observerHandle, observerPassword!);
    await openEvidence(observer, seeded.topic);
    const observerAlpha = recordOf(observer, alphaId);
    await expect(materialAction(observerAlpha, "Open material", { title: alpha })).toHaveCount(1);
    for (const id of [alphaId, betaId, specOne, specTwo]) {
      await expect(observer.locator(`#${recordAnchor("revise-material", id)}-toggle`)).toHaveCount(0);
      await expect(observer.locator(`#${recordAnchor("withdraw-material", id)}-toggle`)).toHaveCount(0);
    }
    await expect(materialAction(observer, "Register a new version", { title: alpha })).toHaveCount(0);
    await expect(materialAction(observer, "Withdraw this material", { title: alpha })).toHaveCount(0);
    await expect(materialAction(observer, "Register a new version", { title: spec, position: { n: 1, of: 3 } }).or(materialAction(observer, "Register a new version", { title: spec, position: { n: 2, of: 3 } })).or(materialAction(observer, "Register a new version", { title: spec, position: { n: 3, of: 3 } }))).toHaveCount(1);
    const observerSpecs = [recordOf(observer, specOne), recordOf(observer, specTwo), recordOf(observer, observerSpec)];
    expect((await positions(observerSpecs, spec, 3, "en")).sort()).toEqual([1, 2, 3]);
    await expect(materialAction(observer, "Open material", { title: spec, position: { n: 1, of: 2 } })).toHaveCount(0);
  } finally {
    await ownerContext.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("the Korean names keep the Korean visible label first, then the title and a Korean position", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-names-ko-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const seeded = seedNamesTopic(directory, unique, "ko");
    const alpha = `알파 메모 ${unique}`;
    const spec = `공용 명세 ${unique}`;
    const alphaId = seeded.material(seeded.ownerHandle, alpha, "Topic members");
    const specOne = seeded.material(seeded.ownerHandle, spec, "Topic members");
    const specTwo = seeded.material(seeded.ownerHandle, spec, "Topic members");

    const page = await context.newPage();
    await signIn(page, seeded.ownerHandle, ownerPassword!);
    await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
    await openEvidence(page, seeded.topic);
    await expect(page.locator("html")).toHaveAttribute("lang", "ko");
    const ko = labels.ko;
    const alphaRef: MaterialRef = { title: alpha };
    const record = recordOf(page, alphaId);

    // The visible label stays the plain Korean label; the exact accessible name is the label, `: ` and the title.
    const open = materialAction(record, ko.open, alphaRef, "ko");
    await expect(open).toHaveCount(1);
    await expect(open).toHaveText(ko.open);
    await expect(materialAction(record, ko.revise, alphaRef, "ko")).toHaveText(ko.revise);
    await expect(materialAction(record, ko.withdraw, alphaRef, "ko")).toHaveText(ko.withdraw);
    await open.click();
    await expect(materialBody(record)).toHaveText(`# ${alpha}`);
    const close = materialAction(record, ko.close, alphaRef, "ko");
    await expect(close).toHaveText(ko.close);
    await close.click();
    await expect(open).toHaveCount(1);

    // The new-version form: its reason field carries the Korean name with the title; the visible label is the plain Korean text.
    await materialAction(record, ko.revise, alphaRef, "ko").click();
    await expect(materialAction(record, ko.revise, alphaRef, "ko")).toHaveAttribute("aria-expanded", "true");
    const reason = versionReason(record, alphaRef, "ko");
    await expect(page.getByLabel(materialName(ko.reason, alphaRef, "ko"), { exact: true })).toHaveCount(1);
    await expect(record.locator("label", { hasText: ko.reason })).toBeVisible();
    await reason.fill("알파만 이 칸을 받는다");
    await expect(reason).toHaveValue("알파만 이 칸을 받는다");

    // Two visible materials with one title: the Korean position form `(n/m)`, one control of each position.
    const found = await positions([recordOf(page, specOne), recordOf(page, specTwo)], spec, 2, "ko");
    expect(found.sort()).toEqual([1, 2]);
    await expect(materialAction(page, ko.open, { title: spec }, "ko")).toHaveCount(0);
    await expect(page.getByRole("button", { name: `${ko.open}: ${spec} (1 of 2)`, exact: true })).toHaveCount(0);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
