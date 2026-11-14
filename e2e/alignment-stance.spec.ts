import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import { expectSharingSelection, getPolicy } from "./sharing-policy";
import {
  appliedCursor, expectTopicVersion, form, formOpener, formUnconfirmedEdited, formUnknown, freshness, keyQuestions, memberRow, openSharedStances,
  openUnderstanding, readAgainButton, readAgainReflected, readySurface, shownTopicVersion, signIn, stateCell, submitForm, understanding, understandingCommit,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!cli || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and both TRACER account passwords");

const notCurrent = "Not current: updates could not be loaded. Your current view has been kept.";
/** The key question field has a hint; its description is the hint, then the problem. */
const keyQuestionHint = "Every key question must be answered for alignment.";

/** Counts the POSTs the page sends to a URL containing `fragment` from now on. */
function countPosts(page: Page, fragment: string): () => number {
  let posts = 0;
  page.on("request", (request: Request) => {
    if (request.method() === "POST" && request.url().includes(fragment)) posts++;
  });
  return () => posts;
}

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
    await signIn(owner, "tracer_owner", ownerPassword, { defaultTimeout: null });
    await signIn(member, "tracer_observer", observerPassword, { defaultTimeout: null });
    await openUnderstanding(owner, topic, null);
    await openUnderstanding(member, topic, null);
    const ownerSurface = await readySurface(understanding(owner));
    const memberSurface = await readySurface(understanding(member));
    const posts = countPosts(owner, "submit_understanding");
    const memberPosts = countPosts(member, "submit_understanding");
    // Without a key question there is nothing to check: the opener says why, does not open and nothing is sent.
    const blockedCheck = formOpener(understanding(member), "Check understanding");
    await expect(blockedCheck).toHaveAttribute("aria-disabled", "true");
    await expect(blockedCheck).toHaveAccessibleDescription("Add a key question before checking understanding.");
    await blockedCheck.click({ force: true });
    await expect(blockedCheck).toHaveAttribute("aria-expanded", "false");
    await expect(memberSurface.getByRole("form", { name: "Check understanding", exact: true })).toHaveCount(0);
    expect(memberPosts()).toBe(0);
    const add = await form(understanding(owner), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(" ");
    await add.getByRole("button", { name: "Add key question", exact: true }).click();
    await expect(add.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(add.getByLabel("Key question", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(add.getByLabel("Key question", { exact: true })).toHaveAccessibleDescription(`${keyQuestionHint} Key question is required`);
    await expect(add.getByLabel("Key question", { exact: true })).toBeFocused();
    expect(posts()).toBe(0);
    const first = `What is the scope ${unique}?`;
    const second = `What must stay unchanged ${unique}?`;
    for (const question of [first, second]) {
      // A confirmed question closes the form; it is opened again for the next one.
      const adding = await form(understanding(owner), "Add key question");
      await adding.getByLabel("Key question", { exact: true }).fill(question);
      await submitForm(owner, adding, "Add key question", understandingCommit);
      await expect(adding.locator('[aria-invalid="true"]')).toHaveCount(0);
      await expect(keyQuestions(memberSurface).getByText(question, { exact: true })).toBeVisible();
    }
    let check = await form(understanding(owner), "Check understanding");
    const postsBeforeCheck = posts();
    await check.getByRole("button", { name: "Check understanding", exact: true }).click();
    await expect(check.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(check.getByLabel("Reason", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(check.getByLabel("Reason", { exact: true })).toHaveAccessibleDescription("Reason is required");
    await expect(check.getByLabel("Reason", { exact: true })).toBeFocused();
    expect(posts()).toBe(postsBeforeCheck);
    const privateAnswer = `Private answer ${unique}`;
    const heldReason = `Private held reason ${unique}`;
    const alignedReason = `Private aligned reason ${unique}`;
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel("Reason", { exact: true }).fill(heldReason);
    const held = await submitForm(owner, check, "Check understanding", understandingCommit);
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/)).toBeVisible();
    await expect(ownerSurface.getByText(/^Aligned at Topic/)).toHaveCount(0);
    check = await form(understanding(owner), "Check understanding");
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel(`Meaning still unclear: ${first}`, { exact: true }).check();
    await check.getByLabel("Reason", { exact: true }).fill("Meaning needs clarification");
    await submitForm(owner, check, "Check understanding", understandingCommit);
    // The newest check renders first; the earlier held check stays in the collapsed history.
    await expect(ownerSurface.getByText(/^Alignment held at Topic v\d+: 1 key question/).first()).toBeVisible();
    check = await form(understanding(owner), "Check understanding");
    await check.getByLabel(first, { exact: true }).fill(privateAnswer);
    await check.getByLabel(second, { exact: true }).fill(`Private second answer ${unique}`);
    await check.getByLabel("Reason", { exact: true }).fill(alignedReason);
    const aligned = await submitForm(owner, check, "Check understanding", understandingCommit);
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    let stance = await form(understanding(owner), "Record stance");
    await expect(stance.getByLabel("Position")).toHaveValue("");
    await expectSharingSelection(stance, "Visibility", initialPolicy);
    // A default is editable; explicitly unset this draft to retain required-field coverage.
    await stance.getByLabel("Visibility").selectOption({ label: "Choose explicitly" });
    await expect(stance.getByLabel("Visibility")).toHaveValue("");
    const postsBeforeStance = posts();
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    // Every problem at once, in field order, with the focus on the first.
    await expect(stance.getByRole("alert")).toHaveText("Not submitted: 3 fields need attention.");
    for (const [role, name, description] of [
      ["combobox", "Position", "Choose a position"],
      ["textbox", "Reason", "Reason is required"],
      ["combobox", "Visibility", "Choose who can see your stance"],
    ] as const) {
      await expect(stance.getByRole(role, { name, exact: true })).toHaveAttribute("aria-invalid", "true");
      await expect(stance.getByRole(role, { name, exact: true })).toHaveAccessibleDescription(description);
    }
    await expect(stance.getByRole("combobox", { name: "Position", exact: true })).toBeFocused();
    expect(await stance.locator('[aria-invalid="true"]').evaluateAll(fields => fields.map(field => field.id))).toEqual(["record-stance-position", "record-stance-reason", "record-stance-visibility"]);
    expect(posts()).toBe(postsBeforeStance);
    const sharedReason = `Shared opposition ${unique}`;
    await stance.getByLabel("Position").selectOption("Oppose");
    await expect(stance.getByLabel("Position")).not.toHaveAttribute("aria-invalid");
    await expect(stance.getByLabel("Position")).not.toHaveAttribute("aria-describedby");
    await expect(stance.getByLabel("Visibility")).toHaveAttribute("aria-invalid", "true");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveAttribute("aria-invalid", "true");
    await expect(stance.getByRole("alert")).toHaveText("Not submitted: 2 fields need attention.");
    await stance.getByLabel("Visibility").selectOption({ label: "Topic members" });
    await stance.getByLabel("Reason", { exact: true }).fill(sharedReason);
    await submitForm(owner, stance, "Record stance", understandingCommit);
    // Opened again, the form is a new draft: no problem, no position or reason, and the visibility follows the default again.
    stance = await form(understanding(owner), "Record stance");
    await expect(stance.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stance.getByLabel("Reason", { exact: true })).not.toHaveAttribute("aria-describedby");
    await expect(stance.getByLabel("Position")).toHaveValue("");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("");
    await expectSharingSelection(stance, "Visibility", initialPolicy);
    // The owner is no related member of a decision, so no row of the member's table is theirs: the shared stance is in the shared-stances disclosure.
    const sharedWithMember = await openSharedStances(member);
    await expect(sharedWithMember.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    await expect(sharedWithMember.getByText(sharedReason, { exact: true })).toBeVisible();
    const privateReason = `Private undecided ${unique}`;
    await stance.getByLabel("Position").selectOption("Undecided");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill(privateReason);
    const privateStance = await submitForm(owner, stance, "Record stance", understandingCommit);
    await expect(ownerSurface.getByText("tracer_owner: Undecided", { exact: true })).toBeVisible();
    // The owner's own row of the table (not related to a decision: `You`) shows the latest stance, private ones included.
    await expect(stateCell(memberRow(ownerSurface, "You"), "Stance")).toHaveText("Undecided");
    await expect(stateCell(memberRow(ownerSurface, "You"), "Stance")).toHaveAttribute("data-state", "undecided");
    await expect(ownerSurface.getByText(/^Aligned at Topic v\d+\.$/)).toBeVisible();
    await ownerSurface.getByText("Stance history", { exact: true }).click();
    await expect(ownerSurface.getByText("tracer_owner: Oppose", { exact: true })).toBeVisible();
    const reflected = member.waitForResponse(response => response.ok() && response.url().includes("read_topic_understanding"));
    await readAgainButton(member).click();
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
    check = await form(understanding(owner), "Check understanding");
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
    await expect(check.getByRole("alert")).toContainText("Outcome unknown:");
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

    const memberAdd = await form(understanding(member), "Add key question");
    const liveQuestion = `Member question after response loss ${unique}?`;
    await memberAdd.getByLabel("Key question", { exact: true }).fill(liveQuestion);
    await submitForm(member, memberAdd, "Add key question", understandingCommit);
    await expect(keyQuestions(ownerSurface).getByText(liveQuestion, { exact: true })).toBeVisible();
    const afterLive = await reloadUnderstanding(owner, ownerSurface);
    expect(afterLive.topic_version).toBeGreaterThan(beforeLoss.topic_version);
    expect(afterLive.my_checks).toHaveLength(beforeLoss.my_checks.length + 1);
    expect(afterLive.my_checks.filter(record => record.alignment_id === lostResult.target_id)).toHaveLength(1);
    // The read the panel shows: its topic version and the cursor that names it exactly.
    const priorVersion = await shownTopicVersion(ownerSurface);
    const priorCursor = await appliedCursor(ownerSurface);
    expect(priorCursor).toBeTruthy();
    const retainedDraft = async () => {
      await expect(check.getByLabel(first, { exact: true })).toHaveValue(privateAnswer);
      await expect(check.getByLabel(second, { exact: true })).toHaveValue(`Retained answer ${unique}`);
      await expect(check.getByLabel(liveQuestion, { exact: true })).toHaveValue("");
      await expect(firstUnclear).toBeChecked();
      await expect(check.getByLabel("Reason", { exact: true })).toHaveValue(uncertainReason);
      await expect(check.getByRole("alert")).toContainText("Outcome unknown:");
    };
    await retainedDraft();
    // Fail every own reflected read until the explicit retry, rather than relying
    // on which background/explicit request happens to reach a one-shot route first.
    await owner.route("**/*read_topic_understanding_reflected*", route => route.abort("failed"));
    await readAgainButton(owner).click();
    await expect(freshness(owner)).toHaveText(notCurrent);
    await expectTopicVersion(ownerSurface, priorVersion);
    expect(await appliedCursor(ownerSurface)).toBe(priorCursor);
    await expect(keyQuestions(ownerSurface).getByText(liveQuestion, { exact: true })).toBeVisible();
    await expect(ownerSurface.getByText(uncertainReason, { exact: true })).toBeVisible();
    await retainedDraft();
    await owner.unroute("**/*read_topic_understanding_reflected*");
    const recoveredRead = await reloadUnderstanding(owner, ownerSurface);
    await expect(freshness(owner)).toHaveText("Up to date");
    expect(recoveredRead.my_checks).toEqual(afterLive.my_checks);
    await retainedDraft();
    const retryRequest = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    const recovered = await submitForm(owner, check, "Check understanding", understandingCommit);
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
    stance = await form(understanding(owner), "Record stance");
    await stance.getByLabel("Position").selectOption("Support");
    await stance.getByLabel("Visibility").selectOption({ label: "Only me" });
    await stance.getByLabel("Reason", { exact: true }).fill("Preserve this stale draft");
    const nextAdd = await form(understanding(owner), "Add key question");
    await nextAdd.getByLabel("Key question", { exact: true }).fill(`New question ${unique}?`);
    await submitForm(owner, nextAdd, "Add key question", understandingCommit);
    await expect(ownerSurface.getByText(/^Recorded for Topic v\d+; the topic is now at v\d+\.$/)).toBeVisible();
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("alert")).toContainText("Context changed since you loaded it; reload to compare");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
    await expect(stance.getByLabel("Position")).toHaveValue("Support");
    await expect(stance.getByLabel("Visibility")).toHaveValue("Holder");
    // The next submission never reaches the server: its outcome is unknown and the inputs stay.
    let abortedStanceBody: string | null = null;
    await owner.route("**/*submit_understanding*", async route => {
      abortedStanceBody = route.request().postData();
      await route.abort("failed");
    }, { times: 1 });
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("alert")).toHaveText(formUnknown);
    expect(abortedStanceBody).not.toBeNull();
    // A changed input is compared with the unconfirmed request before any field rule: nothing is sent and no field is marked.
    const postsBeforeEdited = posts();
    await stance.getByLabel("Reason", { exact: true }).fill("");
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    await expect(stance.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(stance.locator('[aria-invalid="true"]')).toHaveCount(0);
    expect(posts()).toBe(postsBeforeEdited);
    // Reading again does not forget a request whose outcome is unknown: its line and the inputs stay.
    await reloadUnderstanding(owner, ownerSurface);
    await expect(stance.getByRole("alert")).toHaveText(formUnconfirmedEdited);
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("");
    await expect(stance.getByLabel("Position")).toHaveValue("Support");
    await expect(stance.getByLabel("Visibility")).toHaveValue("Holder");
    // Put back, the input confirms the unknown request: the same bytes and command id. It was drafted at the earlier version, so the server refuses it as a conflict.
    await stance.getByLabel("Reason", { exact: true }).fill("Preserve this stale draft");
    const confirming = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    await stance.getByRole("button", { name: "Record stance", exact: true }).click();
    expect((await confirming).postData()).toBe(abortedStanceBody);
    await expect(stance.getByRole("alert")).toContainText("Context changed since you loaded it; reload to compare");
    // Reading again keeps the conflicted draft without its line or a problem; the next submission is pinned to the current version.
    const newContext = await reloadUnderstanding(owner, ownerSurface);
    await expect(stance.getByRole("alert")).toHaveCount(0);
    await expect(stance.getByRole("status")).toHaveCount(0);
    await expect(stance.locator('[aria-invalid="true"]')).toHaveCount(0);
    await expect(stance.getByLabel("Reason", { exact: true })).not.toHaveAttribute("aria-describedby");
    await expect(stance.getByLabel("Position")).toHaveValue("Support");
    await expect(stance.getByLabel("Visibility")).toHaveValue("Holder");
    await expect(stance.getByLabel("Reason", { exact: true })).toHaveValue("Preserve this stale draft");
    const stanceRequest = owner.waitForRequest(request => request.method() === "POST" && request.url().includes("submit_understanding"));
    const freshStance = await submitForm(owner, stance, "Record stance", understandingCommit);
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

type UnderstandingSnapshot = {
  topic_version: number;
  my_checks: { alignment_id: string; topic_version: number; reason: string }[];
  my_stances: { stance_id: string; topic_version: number; position: string; audience: string; reason: string }[];
};
/** The S-07 read the panel applied after the header's `Read again`. */
const reloadUnderstanding = (page: Page, surface: Locator) => readAgainReflected<UnderstandingSnapshot>(page, surface, "read_topic_understanding_reflected");
