import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Response } from "@playwright/test";
import { expectSharingSelection, getPolicy } from "./sharing-policy";

const cli = process.env.IDEAPOT_CLI;
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!cli || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

test("S-07 records versioned private understanding and independent explicitly disclosed stances", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-understanding-"));
  const unique = randomUUID();
  const ownerContext = await browser.newContext();
  const memberContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    const key = `understanding-${unique}`;
    fixture.topics[0] = { key, owner: "tracer_owner", title: `Understanding ${unique}`, purpose: "Compare meanings", members: ["tracer_observer"], related: [] };
    fixture.topics.push({ key: `${key}-private`, owner: "tracer_owner", title: "Unrelated", purpose: "Private", members: [], related: [] });
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((value: { key: string }) => value.key === key).topic_id;
    const initialPolicy = getPolicy(cli, "tracer_owner", topic);
    const owner = await ownerContext.newPage();
    const member = await memberContext.newPage();
    await signIn(owner, "tracer_owner", ownerPassword);
    await signIn(member, "tracer_observer", observerPassword);
    await owner.goto(`/topic/${topic}`);
    await member.goto(`/topic/${topic}`);
    const ownerSurface = await ready(owner);
    const memberSurface = await ready(member);
    // Typing pins a draft to the version it was started on, so this rejected draft stays in the member's context.
    const noQuestions = await form(member, "Check understanding");
    await noQuestions.getByLabel("Reason", { exact: true }).fill("Cannot align without questions");
    await noQuestions.getByRole("button", { name: "Check understanding", exact: true }).click();
    await expect(noQuestions.getByRole("status")).toContainText("Add a key question");
    const add = await form(owner, "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(" ");
    await add.getByRole("button", { name: "Add key question", exact: true }).click();
    await expect(add.getByRole("status")).toContainText("Enter a key question");
    await expect(add.getByLabel("Key question", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(add.getByLabel("Key question", { exact: true })).toHaveAccessibleDescription("Enter a key question.");
    const first = `What is the scope ${unique}?`;
    const second = `What must stay unchanged ${unique}?`;
    for (const question of [first, second]) {
      await add.getByLabel("Key question", { exact: true }).fill(question);
      await commit(owner, add, "Add key question");
      await expect(add.locator('[aria-invalid="true"]')).toHaveCount(0);
      await expect(memberSurface.getByRole("article").getByText(question, { exact: true })).toBeVisible();
    }
    const check = await form(owner, "Check understanding");
    await check.getByRole("button", { name: "Check understanding", exact: true }).click();
    await expect(check.getByRole("status")).toHaveText("Enter a reason. Your inputs are retained.");
    await expect(check.getByLabel("Reason", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(check.getByLabel("Reason", { exact: true })).toHaveAccessibleDescription("Enter a reason.");
    const privateAnswer = `Private answer ${unique}`;
    const heldReason = `Private held reason ${unique}`;
    const alignedReason = `Private aligned reason ${unique}`;
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel("Reason", { exact: true }).fill(heldReason);
    const held = await commit(owner, check, "Check understanding");
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/)).toBeVisible();
    await expect(ownerSurface.getByText(/^Aligned at Topic/)).toHaveCount(0);
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel(`Meaning still unclear: ${first}`, { exact: true }).check();
    await check.getByLabel("Reason", { exact: true }).fill("Meaning needs clarification");
    await commit(owner, check, "Check understanding");
    // The newest check renders first; the earlier held check stays in the collapsed history.
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/).first()).toBeVisible();
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel("Reason", { exact: true }).fill(alignedReason);
    const aligned = await commit(owner, check, "Check understanding");
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    const stance = await form(owner, "Record stance");
    await expect(stance.getByLabel("Position")).toHaveValue("");
    await expectSharingSelection(stance, "Visibility", initialPolicy);
    // A default is editable; explicitly unset this draft to retain required-field coverage.
    await stance.getByLabel("Visibility").selectOption({ label: "Choose explicitly" });
    await expect(stance.getByLabel("Visibility")).toHaveValue("");
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("status")).toContainText("Choose Position and Visibility explicitly");
    for (const [role, name, description] of [
      ["combobox", "Position", "Choose a position explicitly."],
      ["combobox", "Visibility", "Choose visibility explicitly."],
      ["textbox", "Reason", "Enter a reason."],
    ] as const) {
      await expect(stance.getByRole(role, { name, exact: true })).toHaveAttribute("aria-invalid", "true");
      await expect(stance.getByRole(role, { name, exact: true })).toHaveAccessibleDescription(description);
    }
    const sharedReason = `Shared opposition ${unique}`;
    await stance.getByLabel("Position").selectOption("Oppose");
    await expect(stance.getByLabel("Position")).not.toHaveAttribute("aria-invalid");
    await expect(stance.getByLabel("Position")).not.toHaveAttribute("aria-describedby");
    await expect(stance.getByLabel("Visibility")).toHaveAttribute("aria-invalid", "true");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await stance.getByLabel("Visibility").selectOption({ label: "Topic members" });
    await stance.getByLabel("Reason", { exact: true }).fill(sharedReason);
    await commit(owner, stance, "Record stance");
    await expect(stance.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stance.getByLabel("Reason", { exact: true })).not.toHaveAttribute("aria-describedby");
    await expect(memberSurface.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    await expect(memberSurface.getByText(sharedReason, { exact: true })).toBeVisible();
    const privateReason = `Private undecided ${unique}`;
    await stance.getByLabel("Position").selectOption("Undecided");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill(privateReason);
    const privateStance = await commit(owner, stance, "Record stance");
    await expect(ownerSurface.getByText("tracer_owner: Undecided", { exact: true })).toBeVisible();
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    await ownerSurface.getByText("Stance history", { exact: true }).click();
    await expect(ownerSurface.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    const reflected = member.waitForResponse(response => response.ok() && response.url().includes("read_topic_understanding"));
    await memberSurface.getByRole("button", { name: "Reload understanding", exact: true }).click();
    const dto = await (await reflected).text();
    const surfaces = [await member.content(), await member.locator("body").ariaSnapshot(), await member.title(), dto];
    for (const surface of surfaces) {
      for (const secret of [privateAnswer, heldReason, alignedReason, privateReason, held.target_id, aligned.target_id, privateStance.target_id, "Alignment held at Topic", "Aligned at Topic"]) expect(surface).not.toContain(secret);
    }
    expect(dto).not.toContain("Undecided");
    // A committed check with a lost response must retain its exact request across
    // another member's question, live invalidation, and an unsuccessful own read.
    const beforeLoss = await reloadUnderstanding(owner, ownerSurface);
    const uncertainReason = `Uncertain private understanding ${unique}`;
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Retained answer ${unique}`);
    const firstUnclear = check.getByLabel(`Meaning still unclear: ${first}`, { exact: true });
    await firstUnclear.check();
    await check.getByLabel("Reason", { exact: true }).fill(uncertainReason);
    let lostBody: string | null = null;
    let lostResponseBody: string | null = null;
    await owner.route("**/*submit_understanding*", async route => {
      lostBody = route.request().postData();
      const response = await route.fetch();
      expect(response.ok()).toBe(true);
      lostResponseBody = await response.text();
      await route.abort("failed");
    }, { times: 1 });
    await check.getByRole("button", { name: "Check understanding", exact: true }).click();
    await expect(check.getByRole("status")).toContainText("Outcome unknown:");
    expect(lostBody).not.toBeNull();
    expect(lostResponseBody).not.toBeNull();
    const lostResult = JSON.parse(lostResponseBody!) as { target_id: string };
    const original = JSON.parse(lostBody!) as { request: { command_id: string; action: { RecordAlignment: { topic_version: number; answers: unknown[]; reason: string } } } };
    expect(original.request.command_id).toMatch(/^[0-9a-f-]{36}$/);
    expect(original.request.action.RecordAlignment.topic_version).toBe(beforeLoss.topic_version);
    expect(original.request.action.RecordAlignment.answers).toHaveLength(2);
    expect(original.request.action.RecordAlignment.answers).toEqual(expect.arrayContaining([
      expect.objectContaining({ answer: privateAnswer, meaning_unclear: true }),
      expect.objectContaining({ answer: `Retained answer ${unique}`, meaning_unclear: false }),
    ]));
    expect(original.request.action.RecordAlignment.reason).toBe(uncertainReason);

    const memberAdd = await form(member, "Add key question");
    const liveQuestion = `Member question after response loss ${unique}?`;
    await memberAdd.getByLabel("Key question", { exact: true }).fill(liveQuestion);
    await commit(member, memberAdd, "Add key question");
    await expect(ownerSurface.getByRole("article").getByText(liveQuestion, { exact: true })).toBeVisible();
    const afterLive = await reloadUnderstanding(owner, ownerSurface);
    expect(afterLive.topic_version).toBeGreaterThan(beforeLoss.topic_version);
    expect(afterLive.my_checks).toHaveLength(beforeLoss.my_checks.length + 1);
    expect(afterLive.my_checks.filter(record => record.alignment_id === lostResult.target_id)).toHaveLength(1);
    const priorDisplay = await ownerSurface.getByText(/^Topic v\d+ · Read at /).innerText();
    const retainedDraft = async () => {
      await expect(check.getByLabel(first, { exact: true })).toHaveValue(privateAnswer);
      await expect(check.getByLabel(second, { exact: true })).toHaveValue(`Retained answer ${unique}`);
      await expect(check.getByLabel(liveQuestion, { exact: true })).toHaveValue("");
      await expect(firstUnclear).toBeChecked();
      await expect(check.getByLabel("Reason", { exact: true })).toHaveValue(uncertainReason);
      await expect(check.getByRole("status")).toContainText("Outcome unknown:");
    };
    await retainedDraft();
    // Fail every own reflected read until the explicit retry, rather than relying
    // on which background/explicit request happens to reach a one-shot route first.
    await owner.route("**/*read_topic_understanding_reflected*", route => route.abort("failed"));
    await ownerSurface.getByRole("button", { name: "Reload understanding", exact: true }).click();
    await expect(ownerSurface.getByRole("alert")).toHaveText("Understanding updates could not be loaded. Your inputs are retained.");
    await expect(ownerSurface.getByText(priorDisplay, { exact: true })).toBeVisible();
    await expect(ownerSurface.getByRole("article").getByText(liveQuestion, { exact: true })).toBeVisible();
    await expect(ownerSurface.getByText(uncertainReason, { exact: true })).toBeVisible();
    await retainedDraft();
    await owner.unroute("**/*read_topic_understanding_reflected*");
    const recoveredRead = await reloadUnderstanding(owner, ownerSurface);
    await expect(ownerSurface.getByRole("alert")).toHaveCount(0);
    expect(recoveredRead.my_checks).toEqual(afterLive.my_checks);
    await retainedDraft();
    const retryRequest = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    const recovered = await commit(owner, check, "Check understanding");
    const retried = await retryRequest;
    expect(retried.postData()).toBe(lostBody);
    expect(retried.postDataJSON().request.command_id).toBe(original.request.command_id);
    expect(recovered).toEqual(lostResult);
    const afterRetry = await reloadUnderstanding(owner, ownerSurface);
    expect(afterRetry.my_checks).toHaveLength(beforeLoss.my_checks.length + 1);
    expect(afterRetry.my_checks.filter(record => record.alignment_id === recovered.target_id)).toEqual([
      expect.objectContaining({ reason: uncertainReason, topic_version: beforeLoss.topic_version }),
    ]);
    // A later question makes an old alignment historical, not current-version alignment.
    await stance.getByLabel("Position").selectOption("Support");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill("Preserve this stale draft");
    await add.getByLabel("Key question", { exact: true }).fill(`New question ${unique}?`);
    await commit(owner, add, "Add key question");
    await expect(ownerSurface.getByText(/^Recorded for Topic v\d+; the topic is now at v\d+\.$/)).toBeVisible();
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("status")).toContainText("Context changed since you loaded it; reload to compare");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
    await expect(stance.getByLabel("Position")).toHaveValue("Support");
    await expect(stance.getByLabel("Visibility")).toHaveValue("Holder");
    let abortedStanceBody: string | null = null;
    await owner.route("**/*submit_understanding*", async route => {
      abortedStanceBody = route.request().postData();
      await route.abort("failed");
    }, { times: 1 });
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("status")).toContainText("Outcome unknown:");
    expect(abortedStanceBody).not.toBeNull();
    await stance.getByLabel("Reason", { exact: true }).fill("");
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveAttribute("aria-invalid", "true");
    const newContext = await reloadUnderstanding(owner, ownerSurface);
    await expect(stance.getByRole("status")).toHaveCount(0);
    await expect(stance.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stance.getByLabel("Reason", { exact: true })).not.toHaveAttribute("aria-describedby");
    await stance.getByLabel("Reason", { exact: true }).fill("Preserve this stale draft");
    await expect(stance.getByLabel("Position")).toHaveValue("Support");
    await expect(stance.getByLabel("Visibility")).toHaveValue("Holder");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
    const stanceRequest = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    const freshStance = await commit(owner, stance, "Record stance");
    const freshBody = (await stanceRequest).postDataJSON();
    expect(freshBody.request.command_id).not.toBe(JSON.parse(abortedStanceBody!).request.command_id);
    expect(freshBody.request.action.RecordStance).toEqual({
      topic_version: newContext.topic_version,
      position: "Support",
      audience: "Holder",
      reason: "Preserve this stale draft",
    });
    const afterStance = await reloadUnderstanding(owner, ownerSurface);
    expect(afterStance.my_stances).toHaveLength(newContext.my_stances.length + 1);
    expect(afterStance.my_stances.filter(record => record.stance_id === freshStance.target_id)).toEqual([
      expect.objectContaining({
        topic_version: newContext.topic_version,
        position: "Support",
        audience: "Holder",
        reason: "Preserve this stale draft",
      }),
    ]);
    const finalMemberRead = await reloadUnderstanding(member, memberSurface);
    expect(finalMemberRead.my_checks).toHaveLength(0);
    const finalMemberSurfaces = [await member.content(), await member.locator("body").ariaSnapshot(), JSON.stringify(finalMemberRead)];
    for (const surface of finalMemberSurfaces) {
      for (const secret of [uncertainReason, `Retained answer ${unique}`, recovered.target_id, freshStance.target_id, "Preserve this stale draft"]) expect(surface).not.toContain(secret);
    }
  } finally {
    await ownerContext.close();
    await memberContext.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

async function signIn(page: Page, handle: string, password: string) {
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle" }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}
async function ready(page: Page) {
  const surface = page.locator('[data-component="alignment-record"][data-hydrated="true"]');
  await expect(surface).toBeVisible();
  await expect(surface.locator('[data-reflected-cursor]')).toHaveAttribute("data-reflected-cursor", /.+/);
  return surface;
}
async function form(page: Page, name: string): Promise<Locator> {
  const disclosure = page.locator('[data-component="alignment-record"] details').filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}
type UnderstandingSnapshot = {
  topic_version: number;
  my_checks: { alignment_id: string; topic_version: number; reason: string }[];
  my_stances: { stance_id: string; topic_version: number; position: string; audience: string; reason: string }[];
};
async function reloadUnderstanding(page: Page, surface: Locator): Promise<UnderstandingSnapshot> {
  const snapshots = new Map<string, UnderstandingSnapshot>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes("read_topic_understanding_reflected")) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") snapshots.set(dto.cursor, dto.value);
  };
  page.on("response", remember);
  try {
    await surface.getByRole("button", { name: "Reload understanding", exact: true }).click();
    let applied: UnderstandingSnapshot | undefined;
    await expect.poll(async () => {
      const cursor = await surface.locator("[data-reflected-cursor]").getAttribute("data-reflected-cursor");
      applied = cursor ? snapshots.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}
async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_understanding"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_understanding")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}
