import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Page, Route } from "@playwright/test";
import {
  admitScopeAdmin, commit, compactViewport, deletionStage, expectExperienceFloor, form, formOutcome, holdNextResponse, loseNextResponse, materialAction, materialBody, materialState, noHorizontalOverflow, openEvidence,
  materialsName, pendingDeletionHeading, recordAnchor, recordNotDurable, recoveryEnv, requestName, scopeAdmin, seedTopicAccounts, signIn, switchToFullWork, switchToSimpleView, workbench,
} from "./support";
import type { Locale } from "./support";

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
const scopeAdminPassword = process.env.TRACER_SCOPE_ADMIN_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword || !scopeAdminPassword) throw new Error("Set IDEAPOT_CLI and the TRACER owner, observer and scope administrator passwords");

const materialsOf = (page: Page, locale: "en" | "ko" = "en") => page.getByRole("region", { name: materialsName[locale], exact: true });

/** A topic of its own with `tracer_owner` (the registrant) and `tracer_observer` (a reader), and the materials the owner registers for members. */
function seed(directory: string, unique: string, label: string, titles: string[]) {
  const seeded = seedTopicAccounts(directory, `material-deletion-${label}-${unique}`, {
    owner: "tracer_owner", title: `Material deletion ${label} ${unique}`, purpose: `Stop using a source ${unique}`, members: ["tracer_observer"], related: [],
  });
  const materials = titles.map(title =>
    workbench(directory, seeded.topic, "tracer_owner", { RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id);
  return { topic: seeded.topic, materials };
}

test("a deletion request turns the record into a row that names nothing and a reader sees no trace of it", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-"));
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const titleA = `Deletion memo ${unique}`;
    const titleB = `Kept memo ${unique}`;
    const { topic, materials: [a, b] } = seed(directory, unique, "request", [titleA, titleB]);

    const observer = await observerContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!);
    await openEvidence(observer, topic);
    const observerA = observer.locator(`#${recordAnchor("material", a)}`);
    await expect(observerA.getByRole("heading", { name: titleA, exact: true })).toBeVisible();
    // A reader who did not register the material is offered no request.
    await expect(observerA.getByRole("button", { name: new RegExp(`^${requestName}`) })).toHaveCount(0);

    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword!);
    await openEvidence(owner, topic);
    const ownerA = owner.locator(`#${recordAnchor("material", a)}`);
    const ownerB = owner.locator(`#${recordAnchor("material", b)}`);
    await expect(materialAction(ownerB, requestName, { title: titleB })).toBeVisible();
    const request = await form(ownerA, requestName, { title: titleA });
    // What confirming does is said before it is done: the read and reuse stop now and the deletion is not confirmed.
    await expect(request).toContainText("nobody can open, share, cite or reuse this text again");
    await expect(request).toContainText("the AI answers and summaries made from it can no longer be read, selected, shared or reused");
    await expect(request).toContainText("Deletion is not confirmed yet");
    // `commit` checks the opener is gone, the sentence beside where it was and the focus on the same `material-{id}` record.
    await commit(owner, request, requestName);
    await expect(formOutcome(owner, recordAnchor("delete-material", a))).toBeVisible();
    await expect(ownerA).toBeFocused();
    await expect(ownerA.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    // The server removed the stored text when it accepted the request; only the operator's statements are open, so the row says so and never "deleted".
    await expect(materialState(ownerA)).toContainText(deletionStage.en.remaining);
    await expect(ownerA.getByRole("button")).toHaveCount(1);
    await expect(ownerA.getByRole("button", { name: deletionStage.en.retry, exact: true })).toBeVisible();
    await expect(ownerA).not.toContainText(deletionStage.en.confirmed);
    await expect(ownerA).toContainText("AI answers and summaries made from it are withheld");
    await expect(materialsOf(owner)).not.toContainText(titleA);
    await expect(ownerB.getByRole("heading", { name: titleB, exact: true })).toBeVisible();

    // The row is the server's state, not the page's: it stays across a reload, still without the title.
    await openEvidence(owner, topic);
    await expect(ownerA.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialsOf(owner)).not.toContainText(titleA);

    // The reader has no body, no record, no row and no word about it.
    await openEvidence(observer, topic);
    await expect(observer.locator(`#${recordAnchor("material", b)}`).getByRole("heading", { name: titleB, exact: true })).toBeVisible();
    await expect(observerA).toHaveCount(0);
    await expect(observer.getByText(pendingDeletionHeading, { exact: true })).toHaveCount(0);
    await expect(observer.locator("main")).not.toContainText(titleA);
  } finally {
    await ownerContext.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a deletion request whose answer is lost converges to the row and replaying it records nothing twice", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-lost-"));
  const context = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Lost request memo ${unique}`;
    const { topic, materials: [a] } = seed(directory, unique, "lost", [title]);
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    let commands = 0;
    page.on("request", sent => { if (sent.method() === "POST" && sent.url().includes("submit_workbench")) commands++; });
    const record = page.locator(`#${recordAnchor("material", a)}`);
    const request = await form(record, requestName, { title });
    const lost = await loseNextResponse(page, "submit_workbench");
    await request.getByRole("button", { name: "Confirm deletion request", exact: true }).click();
    // The server recorded the request before the answer was dropped: the live read turns the record into the row without a reload.
    await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(record)).toContainText(deletionStage.en.remaining);
    await expect(materialsOf(page)).not.toContainText(title);
    // No receipt arrived, yet the row is the record's end state: no request is left to retry (the one button checks the removal again), the work mode
    // holds nothing unconfirmed, and the focus went to the row as a receipt would have sent it.
    await expect(record).toBeFocused();
    await expect(formOutcome(page, recordAnchor("delete-material", a))).toBeVisible();
    await expect(record.getByRole("button")).toHaveCount(1);
    await expect(page.getByRole("form", { name: requestName, exact: true })).toHaveCount(0);
    await switchToSimpleView(page);
    await switchToFullWork(page);
    const first = lost();
    expect(commands).toBe(1);

    // Sending the lost request again, byte for byte and with the same session, gets the first result and cursor.
    const headers = Object.fromEntries(Object.entries(first.request.headers()).filter(([name]) => !["host", "content-length", "cookie"].includes(name.toLowerCase())));
    const replay = await page.request.post(first.request.url(), { data: first.body, headers });
    expect(replay.ok(), await replay.text()).toBe(true);
    expect(await replay.text()).toBe(first.text);
    expect(commands).toBe(1);

    // Still one row after a reload, and nothing of the material.
    await openEvidence(page, topic);
    await expect(page.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toHaveCount(1);
    await expect(materialsOf(page)).not.toContainText(title);

    const observer = await observerContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!);
    await openEvidence(observer, topic);
    await expect(observer.locator(`#${recordAnchor("material", a)}`)).toHaveCount(0);
    await expect(observer.getByText(pendingDeletionHeading, { exact: true })).toHaveCount(0);
    await expect(observer.locator("main")).not.toContainText(title);
  } finally {
    await context.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("an administrator who did not register a material requests deletion of its text and the registrant sees the row too", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-admin-"));
  const adminContext = await browser.newContext();
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Administered memo ${unique}`;
    const seeded = seedTopicAccounts(directory, `material-deletion-admin-${unique}`, {
      owner: "tracer_owner", title: `Material deletion admin ${unique}`, purpose: `Stop using a source ${unique}`, members: ["tracer_observer"], related: [],
    });
    const material = workbench(directory, seeded.topic, "tracer_owner", { RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    // The seeded sharing administrator becomes a member of this topic only, which is what makes it this topic's administrator.
    admitScopeAdmin(seeded.topic, seeded.accountId("tracer_owner"));

    const observer = await observerContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!);
    await openEvidence(observer, seeded.topic);
    const observed = observer.locator(`#${recordAnchor("material", material)}`);
    await expect(observed.getByRole("heading", { name: title, exact: true })).toBeVisible();
    // A member who neither registered the material nor administers the topic is offered nothing.
    await expect(observed.getByRole("button", { name: new RegExp(`^${requestName}`) })).toHaveCount(0);

    const admin = await adminContext.newPage();
    await signIn(admin, scopeAdmin, scopeAdminPassword!);
    await openEvidence(admin, seeded.topic);
    const adminRecord = admin.locator(`#${recordAnchor("material", material)}`);
    await expect(adminRecord.getByRole("heading", { name: title, exact: true })).toBeVisible();
    const request = await form(adminRecord, requestName, { title });
    await commit(admin, request, requestName);
    await expect(adminRecord).toBeFocused();
    await expect(adminRecord.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(adminRecord)).toContainText(deletionStage.en.remaining);
    await expect(materialsOf(admin)).not.toContainText(title);

    // The registrant did nothing and sees the same row; the observer still sees no trace of it.
    const owner = await ownerContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword!);
    await openEvidence(owner, seeded.topic);
    const ownerRecord = owner.locator(`#${recordAnchor("material", material)}`);
    await expect(ownerRecord.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(ownerRecord)).toContainText(deletionStage.en.remaining);
    await expect(ownerRecord.getByRole("button")).toHaveCount(1);
    await expect(materialsOf(owner)).not.toContainText(title);

    await openEvidence(observer, seeded.topic);
    await expect(observed).toHaveCount(0);
    await expect(observer.locator("main")).not.toContainText(title);
  } finally {
    await adminContext.close();
    await ownerContext.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

const wording = {
  en: {
    open: requestName, confirm: "Confirm deletion request", heading: pendingDeletionHeading, state: deletionStage.en.remaining, retry: deletionStage.en.retry,
    impact: /nobody can open, share, cite or reuse this text again.*AI answers and summaries made from it can no longer be read, selected, shared or reused/,
    outcome: "Deletion requested. The original text can no longer be used; deletion is not confirmed yet.",
  },
  ko: {
    open: "원문 삭제 요청하기", confirm: "삭제 요청 확인", heading: "삭제 확인 중인 자료", state: deletionStage.ko.remaining, retry: deletionStage.ko.retry,
    impact: /더 이상 열람·공유·인용·재사용할 수 없고, 이 원문으로 만든 AI 답변·요약도 열람·선택·공유·재사용할 수 없습니다/,
    outcome: "삭제를 요청했습니다. 원문은 더 이상 사용할 수 없으며, 삭제는 아직 확인되지 않았습니다.",
  },
} as const;
const widths = [{ width: 320, height: 568 }, compactViewport, { width: 719, height: 900 }, { width: 1280, height: 900 }];

/** The confirmation of a deletion request made with the keyboard alone, in `locale`, at each contracted width: one material per width. */
async function confirmByKeyboard(browser: Browser, locale: Locale) {
  test.setTimeout(300_000);
  const directory = mkdtempSync(join(tmpdir(), `ideapot-material-deletion-keys-${locale}-`));
  const contexts: BrowserContext[] = [];
  try {
    const unique = randomUUID();
    const titles = widths.map(size => `Keyboard memo ${size.width} ${unique}`);
    const { topic, materials } = seed(directory, unique, `keys-${locale}`, titles);
    const text = wording[locale];
    for (const [index, size] of widths.entries()) {
      const context = await browser.newContext({ viewport: size });
      contexts.push(context);
      const page = await context.newPage();
      await signIn(page, "tracer_owner", ownerPassword!);
      if (locale === "ko") await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
      await openEvidence(page, topic);
      if (locale === "ko") await expect(page.locator("html")).toHaveAttribute("lang", "ko");
      const id = materials[index];
      const title = titles[index];
      const record = page.locator(`#${recordAnchor("material", id)}`);
      const opener = materialAction(record, text.open, { title }, locale);
      await opener.focus();
      await page.keyboard.press("Enter");
      await expect(opener).toHaveAttribute("aria-expanded", "true");
      // The form has no field: the next stop is the one button that confirms, and the impact sentence describes it.
      await page.keyboard.press("Tab");
      const confirm = record.getByRole("button", { name: text.confirm, exact: true });
      await expect(confirm).toBeFocused();
      await expect(confirm).toHaveAccessibleDescription(text.impact);
      await page.keyboard.press("Enter");
      await expect(record.getByRole("heading", { name: text.heading, exact: true })).toBeVisible();
      await expect(record).toBeFocused();
      await expect(materialState(record)).toContainText(text.state);
      await expect(formOutcome(page, recordAnchor("delete-material", id))).toHaveText(text.outcome);
      await expect(record.getByRole("button")).toHaveCount(1);
      await expect(materialsOf(page, locale)).not.toContainText(title);
      await noHorizontalOverflow(materialsOf(page, locale));
    }
  } finally {
    for (const context of contexts) await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
}

/** Checking a requested deletion again with the keyboard alone, in `locale`: the result is announced, the focus stays on the button, a reload says the same. */
async function checkAgainByKeyboard(browser: Browser, locale: Locale) {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), `ideapot-material-deletion-check-${locale}-`));
  const ownerContext = await browser.newContext();
  const observerContext = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Check again memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, `check-${locale}`, [title]);
    const text = wording[locale];
    const stage = deletionStage[locale];
    const page = await ownerContext.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    if (locale === "ko") await ownerContext.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    const opener = materialAction(record, text.open, { title }, locale);
    await opener.focus();
    await page.keyboard.press("Enter");
    await expect(opener).toHaveAttribute("aria-expanded", "true");
    await page.keyboard.press("Tab");
    await expect(record.getByRole("button", { name: text.confirm, exact: true })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(materialState(record)).toContainText(stage.remaining);
    // The stage is a sentence, not a colour: the reason that keeps it open is listed and nothing says the deletion is done.
    await expect(record).toContainText(stage.open);
    await expect(record.getByRole("listitem").filter({ hasText: stage.unattested })).toBeVisible();
    // The recovery record is configured in this stack and holds the request: a miswired record would be one more `Remaining` reason, so its absence is asserted.
    await expect(record.getByRole("listitem").filter({ hasText: recordNotDurable[locale] })).toHaveCount(0);
    await expect(record).not.toContainText(stage.confirmed);

    const retry = record.getByRole("button", { name: stage.retry, exact: true });
    await retry.focus();
    await page.keyboard.press("Enter");
    // The result is announced as a status, and the button that ran is still the focus.
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(retry).toBeFocused();
    await expect(retry).toBeEnabled();
    await expect(materialState(record)).toContainText(stage.remaining);
    await noHorizontalOverflow(materialsOf(page, locale));

    // The stage is read from the stores again after a reload: the same sentence, still not confirmed.
    await openEvidence(page, topic);
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(record).not.toContainText(stage.confirmed);

    // Someone who may not ask has no row and no button, and learns nothing about it.
    const observer = await observerContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!);
    await openEvidence(observer, topic);
    await expect(observer.locator(`#${recordAnchor("material", id)}`)).toHaveCount(0);
    await expect(observer.getByRole("button", { name: stage.retry, exact: true })).toHaveCount(0);
  } finally {
    await ownerContext.close();
    await observerContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
}

test("checking a requested deletion again by keyboard announces the result and keeps the focus in English", async ({ browser }) => {
  await checkAgainByKeyboard(browser, "en");
});

test("checking a requested deletion again by keyboard announces the result and keeps the focus in Korean", async ({ browser }) => {
  await checkAgainByKeyboard(browser, "ko");
});

const progressPattern = "**/*read_workbench_deletion_progress*";

type ProgressAnswer = { stage: string; reasons: string[] };
const stillRemoving = (body: ProgressAnswer) => { body.stage = "Removing"; };
/** The answer after the removal and before the outcome of the request reached the recovery record. */
const recordBehind = (body: ProgressAnswer) => { body.stage = "Remaining"; body.reasons = ["RecordNotDurable", "InventoryUnattested"]; };

/** Answers the progress read as the server's real answer changed by `change` (the stage "removing" unless given) while `early` says so; the other reads pass through. */
async function answerRemoving(page: Page, early: (read: number) => boolean, change = stillRemoving) {
  let reads = 0;
  await page.route(progressPattern, async route => {
    const read = ++reads;
    if (!early(read)) return route.continue();
    const response = await route.fetch();
    const body = await response.json() as ProgressAnswer;
    change(body);
    await route.fulfill({ response, json: body });
  });
  return () => reads;
}

test("a row drawn before the removal ended reads its progress again and shows the new state without a press or a focus change", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-early-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Early read memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, "early", [title]);
    const stage = deletionStage.en;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    // Only the first answer is the early one: the stage the server derives later is the real one.
    const reads = await answerRemoving(page, read => read === 1);
    const request = await form(record, requestName, { title });
    await commit(page, request, requestName);
    await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.remaining);
    // Nothing was pressed: the one read that was early was followed by an automatic one, and the focus did not move.
    expect(reads()).toBeGreaterThanOrEqual(2);
    await expect(record).toBeFocused();
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toHaveCount(0);
    await expect(record).not.toContainText(stage.removing);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a row drawn before the recovery record held the request drops that reason without a press or a focus change", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-record-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Late record memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, "record", [title]);
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    const behind = record.getByRole("listitem").filter({ hasText: recordNotDurable.en });
    // Every answer comes before the record holds the request until the row was seen saying so; the next one is the server's own.
    let lagging = true;
    const reads = await answerRemoving(page, () => lagging, recordBehind);
    const request = await form(record, requestName, { title });
    await commit(page, request, requestName);
    await expect(behind).toHaveCount(1);
    await expect(materialState(record)).toContainText(deletionStage.en.remaining);
    lagging = false;
    await expect(behind).toHaveCount(0);
    await expect(materialState(record)).toContainText(deletionStage.en.remaining);
    expect(reads()).toBeGreaterThanOrEqual(2);
    await expect(record).toBeFocused();
    await expect(record.getByRole("status").filter({ hasText: deletionStage.en.checked })).toHaveCount(0);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a row whose removal never ends stops reading after six reads and the check button still works", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-endless-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Endless removal memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, "endless", [title]);
    const stage = deletionStage.en;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    const reads = await answerRemoving(page, () => true);
    const request = await form(record, requestName, { title });
    await commit(page, request, requestName);
    await expect(materialState(record)).toContainText(stage.removing);
    // The first read and the five repeats after 0.5, 1, 2, 4 and 8 seconds; then none.
    await expect.poll(reads, { timeout: 40_000 }).toBe(6);
    // A schedule that kept doubling would send the seventh read 16 s after the sixth.
    await page.waitForTimeout(17_000);
    expect(reads()).toBe(6);
    await expect(materialState(record)).toContainText(stage.removing);
    // The check is the person's: its answer (not rewritten) is shown and announced.
    const retry = record.getByRole("button", { name: stage.retry, exact: true });
    await expect(retry).toBeEnabled();
    await retry.click();
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.remaining);
    expect(reads()).toBe(6);
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

test("a check pressed while an automatic read waits for its answer keeps its own state, notice and focus when the late answer says removing", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-late-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Late read memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, "late", [title]);
    const stage = deletionStage.en;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    // The first answer is early; the second (the first automatic repeat) is held and, when released, still says "removing".
    const gate = Promise.withResolvers<void>();
    let reads = 0;
    await page.route(progressPattern, async route => {
      const read = ++reads;
      if (read > 2) return route.continue();
      const response = await route.fetch();
      if (read === 2) await gate.promise;
      const body = await response.json() as { stage: string };
      body.stage = "Removing";
      await route.fulfill({ response, json: body });
    });
    const request = await form(record, requestName, { title });
    await commit(page, request, requestName);
    await expect.poll(() => reads).toBe(2);
    const retry = record.getByRole("button", { name: stage.retry, exact: true });
    await retry.focus();
    await page.keyboard.press("Enter");
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(retry).toBeFocused();
    gate.resolve();
    await page.waitForTimeout(1_000);
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(materialState(record)).not.toContainText(stage.removing);
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toHaveCount(1);
    await expect(retry).toBeFocused();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

/**
 * A row whose first answer is early (removing) and whose first automatic repeat is held; the focus is put where `focusOn` says while it is held, and the
 * repeat is then released saying the deletion is confirmed.
 */
async function confirmByItself(browser: Browser, focusOn: "check" | "row") {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), `ideapot-material-deletion-confirms-${focusOn}-`));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const title = `Confirms by itself memo ${unique}`;
    const { topic, materials: [id] } = seed(directory, unique, `confirms-${focusOn}`, [title]);
    const stage = deletionStage.en;
    const page = await context.newPage();
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", id)}`);
    const noticeId = `${recordAnchor("delete-progress", id)}-notice`;
    const notice = page.locator(`[id="${noticeId}"]`);
    const gate = Promise.withResolvers<void>();
    let reads = 0;
    await page.route(progressPattern, async route => {
      const read = ++reads;
      if (read > 2) return route.continue();
      const response = await route.fetch();
      if (read === 2) await gate.promise;
      const body = await response.json() as ProgressAnswer;
      if (read === 1) body.stage = "Removing";
      else { body.stage = "Confirmed"; body.reasons = []; }
      await route.fulfill({ response, json: body });
    });
    const request = await form(record, requestName, { title });
    await commit(page, request, requestName);
    await expect.poll(() => reads).toBe(2);
    const retry = record.getByRole("button", { name: stage.retry, exact: true });
    await expect(retry).toBeVisible();
    // The focus is set without a press.
    if (focusOn === "check") await retry.focus();
    else await record.focus();
    await expect(focusOn === "check" ? retry : record).toBeFocused();
    gate.resolve();
    await expect(record.getByRole("heading", { name: "Material whose deletion is confirmed", exact: true })).toBeVisible();
    await expect(retry).toHaveCount(0);
    if (focusOn === "check") {
      // The button that had the focus went away: the focus follows to the notice, as after a press (on the old code the document's body has it).
      await expect.poll(() => page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName)).toBe(noticeId);
      await expect(notice).toBeFocused();
      await expect(notice).toContainText("Checked again. Deletion is confirmed.");
    } else {
      // An automatic read never takes the focus from what the person is doing, and adds no notice.
      await page.waitForTimeout(1_000);
      await expect(record).toBeFocused();
      await expect(notice).toHaveCount(0);
    }
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
}

test("an automatic read that confirms the deletion while the focus is on Check again moves the focus to the confirmed notice", async ({ browser }) => {
  await confirmByItself(browser, "check");
});

test("an automatic read that confirms the deletion leaves the focus alone when it is not on Check again", async ({ browser }) => {
  await confirmByItself(browser, "row");
});

test("confirming a deletion request by keyboard lands on the row at every contracted width in English", async ({ browser }) => {
  await confirmByKeyboard(browser, "en");
});

test("confirming a deletion request by keyboard lands on the row at every contracted width in Korean", async ({ browser }) => {
  await confirmByKeyboard(browser, "ko");
});

/**
 * The row a body read showed first (the list still names the material) and the row the list shows later are one row: a check under way
 * is not stopped or asked again, the focus is on its button once the answer is in, and its answer is announced once (8.20). `order` says
 * which reaches the page first: the list that catches up with the request, or the check's answer.
 */
async function checkUnderWayWhileListCatchesUp(browser: Browser, order: "list-first" | "answer-first") {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-material-deletion-seam-"));
  const desktop = { width: 1440, height: 900 };
  const context = await browser.newContext({ viewport: desktop });
  const page = await context.newPage();
  const listPattern = "**/*read_topic_workbench_reflected*";
  const listGate = Promise.withResolvers<void>();
  // The list read is asked and answered by the server at once, and reaches the page only when the test lets it.
  const heldList = async (route: Route) => {
    const response = await route.fetch().catch(() => undefined);
    await listGate.promise;
    if (response) await route.fulfill({ response }).catch(() => {});
    else await route.abort().catch(() => {});
  };
  try {
    const unique = randomUUID();
    const titleA = `Seam memo A ${unique}`;
    const titleB = `Seam memo B ${unique}`;
    const { topic, materials: [a, b] } = seed(directory, unique, "seam", [titleA, titleB]);
    const stage = deletionStage.en;
    await signIn(page, "tracer_owner", ownerPassword!);
    await openEvidence(page, topic);
    const record = page.locator(`#${recordAnchor("material", a)}`);
    const anchorA = recordAnchor("material", a);
    const anchorB = recordAnchor("material", b);
    // The list draws the readable materials first and the progress rows after them: A's place moves behind B when the list shows A's row.
    const precedes = (first: string, second: string) => page.evaluate(({ first, second }) => {
      const one = document.getElementById(first);
      const two = document.getElementById(second);
      return one !== null && two !== null && (one.compareDocumentPosition(two) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    }, { first, second });
    expect(await precedes(anchorA, anchorB)).toBe(true);
    await materialAction(record, "Open material", { title: titleA }).click();
    await expect(materialBody(record)).toHaveText(`# ${titleA}`);

    let progressReads = 0;
    let retries = 0;
    page.on("request", sent => {
      if (sent.method() !== "POST") return;
      if (sent.url().includes("read_workbench_deletion_progress")) progressReads++;
      if (sent.url().includes("retry_workbench_deletion")) retries++;
    });
    // The list is held while the deletion is requested, so the open body's read is the first to say the text awaits confirmation.
    await page.route(listPattern, heldList);
    workbench(directory, topic, "tracer_owner", { RequestMaterialDeletion: { material_id: a } }, { env: recoveryEnv() });
    await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    expect(await precedes(anchorA, anchorB)).toBe(true);
    const base = recordAnchor("delete-progress", a);
    const retry = page.locator(`[id="${base}-retry"]`);
    await expect(retry).toBeVisible();
    await retry.evaluate(node => { Reflect.set(node, "ipSameRow", true); });
    const sameButton = () => retry.evaluate(node => Reflect.get(node, "ipSameRow") === true);

    // Every time a result sentence element of the check is put into the page (a live region announces what is added); an element that is
    // only moved (the list reordering around it) is the same element and is not counted again.
    const countKey = `ipNoticeAdded${randomUUID().replaceAll("-", "")}`;
    await page.evaluate(({ countKey, id }) => {
      let added = 0;
      const counted = new WeakSet<Element>();
      const noticesIn = (node: Node): Element[] => node instanceof Element ? [...(node.id === id ? [node] : []), ...node.querySelectorAll(`[id="${id}"]`)] : [];
      new MutationObserver(records => {
        for (const change of records) for (const node of change.addedNodes) for (const notice of noticesIn(node)) if (!counted.has(notice)) { counted.add(notice); added++; }
      }).observe(document.body, { subtree: true, childList: true });
      Reflect.set(window, countKey, () => added);
    }, { countKey, id: `${base}-notice` });

    const releaseCheck = await holdNextResponse(page, "retry_workbench_deletion");
    await retry.focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => retries).toBe(1);
    const readsBefore = progressReads;

    if (order === "list-first") {
      // The list catches up while the check is under way: A is now the list's row, after B.
      listGate.resolve();
      await expect.poll(() => precedes(anchorB, anchorA)).toBe(true);
      await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
      expect(await sameButton()).toBe(true);
      // The check is still under way on the same button (a button that is busy is disabled, so the focus is given back only with the answer).
      await expect(retry).toHaveAttribute("aria-busy", "true");
      expect(retries).toBe(1);
      expect(progressReads).toBe(readsBefore);
      await releaseCheck();
    } else {
      // The answer comes first and is told; the list that catches up afterwards changes nothing about it.
      await releaseCheck();
      await expect(record.getByRole("status").filter({ hasText: stage.checked })).toHaveCount(1);
      await expect(retry).toBeFocused();
      listGate.resolve();
      await expect.poll(() => precedes(anchorB, anchorA)).toBe(true);
      await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    }
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toHaveCount(1);
    await expect(retry).toBeFocused();
    await expect(retry).toBeEnabled();
    expect(await sameButton()).toBe(true);
    expect(retries).toBe(1);
    expect(progressReads).toBe(readsBefore);
    expect(await page.evaluate(countKey => Reflect.get(window, countKey)() as number, countKey)).toBe(1);

    for (const viewport of [desktop, compactViewport]) {
      await page.setViewportSize(viewport);
      await expectExperienceFloor(record, { present: [retry] });
    }
  } finally {
    listGate.resolve();
    await page.unroute(listPattern, heldList).catch(() => {});
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
}

test("a check under way on a progress row the body read started goes on when the list catches up first", async ({ browser }) => {
  await checkUnderWayWhileListCatchesUp(browser, "list-first");
});

test("a check under way on a progress row the body read started keeps its answer and focus when the list catches up after it", async ({ browser }) => {
  await checkUnderWayWhileListCatchesUp(browser, "answer-first");
});
