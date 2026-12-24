import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { alsoShare, askSession, captureSources, commit, form, formOutcome, jobCommit, noLeaks, openEvidence, openPrivatePanel, openSession, partialPerspectiveNotice, permissionPanel, permissionRow, privatePanel, ready, recordAnchor, recordTail, reconnect, reloadWorkbench, shareItem, sharedMaterialMetadata, sharingOutcome, sharingPreview, sharingReason, signIn, submitForm } from "./support";

const cli = process.env.IDEAPOT_CLI;
const passwords = {
  tracer_owner: process.env.TRACER_OWNER_PASSWORD,
  tracer_observer: process.env.TRACER_OBSERVER_PASSWORD,
  tracer_consultant: process.env.TRACER_CONSULTANT_PASSWORD,
};
if (!cli || Object.values(passwords).some(value => !value)) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const inputBudget = Number(process.env.IDEAPOT_CONTEXT_INPUT_BUDGET);
if (!Number.isSafeInteger(inputBudget) || inputBudget < 1 || inputBudget > 0xffff_ffff) {
  throw new Error("Set IDEAPOT_CONTEXT_INPUT_BUDGET to the e2e server's positive u32 budget");
}

test("selected sharing, derived-input boundaries, cancellation and withdrawal", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-sharing-"));
  const unique = randomUUID();
  const key = `sharing-${unique}`;
  const memoTitle = `Restricted memo ${unique}`;
  const memoBody = `Consultant-only material body ${unique}`;
  const memoLocation = `https://example.test/memos/${unique}`;
  const memoRevision = `revision-${unique}`;
  const chosenInsight = `Selected insight ${unique}`;
  const omittedInsight = `Unselected insight ${unique}`;
  const questions = [`First private question ${unique}`, `Second private question ${unique}`];
  const contexts = await Promise.all([browser.newContext(), browser.newContext(), browser.newContext()]);
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [{ key, owner: "tracer_owner", title: `Sharing boundaries ${unique}`, purpose: "Review only explicitly selected content", members: ["tracer_observer", "tracer_consultant"], related: [] }];
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted sharing topic");
    const ownerId = seeded.people.find((entry: { handle: string }) => entry.handle === "tracer_owner").account_id as string;
    const membership = (action: "admit" | "remove", handle: string) =>
      execFileSync(cli!, ["admin", "topic-member", action, "--topic", topic, "--actor-id", ownerId, "--member-handle", handle], { env: process.env, stdio: ["ignore", "pipe", "pipe"] });
    const [owner, observer, consultant] = await Promise.all(contexts.map(context => context.newPage()));
    await captureSources(owner);
    await signIn(owner, "tracer_owner", passwords.tracer_owner!, { defaultTimeout: null });
    await signIn(observer, "tracer_observer", passwords.tracer_observer!, { defaultTimeout: null });
    await signIn(consultant, "tracer_consultant", passwords.tracer_consultant!, { defaultTimeout: null });
    for (const page of [owner, observer, consultant]) { await openEvidence(page, topic); }

    const registration = await form(consultant, "Register material");
    await registration.getByLabel("Material title").fill(memoTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "restricted.md", mimeType: "text/markdown", buffer: Buffer.from(memoBody) });
    await expect(registration.getByText(memoBody, { exact: true })).toBeVisible();
    await registration.getByLabel("Original location", { exact: true }).fill(memoLocation);
    await registration.getByLabel("Original version", { exact: true }).fill(memoRevision);
    await registration.getByLabel("Authored on (UTC date)", { exact: true }).fill("2026-10-01");
    await registration.getByLabel("Audience").selectOption({ label: "Only me" });
    const material = await commit(consultant, registration, "Register material");
    await consultant.getByRole("region", { name: "Materials", exact: true }).getByRole("button", { name: "Share", exact: true }).click();
    await chooseRecipients(consultant, ["tracer_owner"]);
    const consultantPreview = sharingPreview(consultant);
    await expect(sharedMaterialMetadata(consultantPreview)).toContainText(memoLocation);
    await expect(sharedMaterialMetadata(consultantPreview)).toContainText(memoRevision);
    await expect(sharedMaterialMetadata(consultantPreview)).toContainText("2026-10-01");
    await confirmShare(consultant);
    await expect(consultant.locator(`#${recordAnchor("material", material.target_id)}`)).toContainText("Only me · shared with tracer_owner");

    await reloadWorkbench(owner);
    await expect(sharedMaterialMetadata(owner.getByRole("region", { name: "Shared with you", exact: true }))).toContainText(memoLocation);
    await expect(owner.getByRole("region", { name: "Materials", exact: true })).toContainText("Shared with you by tracer_consultant");
    await openSession(owner, "always");
    await expect(owner.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    // The summary form's material picker is open (and mounted) while materials are registered.
    const picker = await form(owner, "Generate summary");

    // Successful workbench commits refresh the mounted summary-material picker.
    const freshPrivateTitle = `New private attachment ${unique}`;
    const freshPrivateBody = `New private attachment body ${unique}`;
    const ownerRegistration = await form(owner, "Register material");
    await ownerRegistration.getByLabel("Material title").fill(freshPrivateTitle);
    await ownerRegistration.getByLabel("Material file").setInputFiles({ name: "new-private.md", mimeType: "text/markdown", buffer: Buffer.from(freshPrivateBody) });
    await ownerRegistration.getByLabel("Audience").selectOption({ label: "Only me" });
    await commit(owner, ownerRegistration, "Register material");
    await expect(picker.getByRole("checkbox", { name: `Attach material: ${freshPrivateTitle}`, exact: true })).toBeVisible();
    await expect(picker.getByRole("checkbox", { name: `Attach material: ${freshPrivateTitle}`, exact: true })).not.toBeChecked();

    // Notifications refresh materials registered by another member without a reload.
    const freshTopicTitle = `New topic attachment ${unique}`;
    // The earlier success closed the consultant's form; it opens again.
    await form(consultant, "Register material");
    await registration.getByLabel("Material title").fill(freshTopicTitle);
    await registration.getByLabel("Material file").setInputFiles({ name: "new-topic.md", mimeType: "text/markdown", buffer: Buffer.from("New topic material") });
    await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
    await commit(consultant, registration, "Register material");
    await expect(picker.getByRole("checkbox", { name: `Attach material: ${freshTopicTitle}`, exact: true })).toBeVisible();
    await expect(picker.getByRole("checkbox", { name: `Attach material: ${freshTopicTitle}`, exact: true })).not.toBeChecked();
    let sessionId = "";
    for (const question of questions) {
      await owner.getByRole("textbox", { name: "Question", exact: true }).fill(question);
      const [response] = await Promise.all([
        owner.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST"),
        owner.getByRole("button", { name: "Ask privately", exact: true }).click(),
      ]);
      expect(response.ok()).toBe(true);
      const asked = await askSession<{ session_id: string; turns: { turn_id: string }[] }>(owner, response);
      sessionId = asked.session_id;
      await expect(owner.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
      // A confirmed question lands on its Q&A turn; the next form opens only after that, or the late landing would take its focus.
      await expect(owner.locator(`#${recordAnchor("qa", asked.turns.at(-1)!.turn_id)}`)).toBeFocused();
    }
    for (const body of [chosenInsight, omittedInsight]) {
      // The insight form opens on demand; a confirmed save closes it, so each insight opens it (again).
      const insight = await form(owner, "Save insight");
      const field = insight.getByRole("textbox", { name: "Insight", exact: true });
      await field.fill(body);
      let releaseSave!: () => void;
      const saveGate = new Promise<void>(resolve => { releaseSave = resolve; });
      const saving = owner.waitForRequest(request => request.url().includes("save_private_insight"));
      await owner.route("**/*save_private_insight*", async route => { await saveGate; await route.continue(); });
      try {
        await insight.getByRole("button", { name: "Save insight", exact: true }).click();
        await saving;
        await expect(field).toBeDisabled();
        await expect(field).toHaveValue(body);
      } finally { releaseSave(); }
      await expect(formOutcome(owner, "private-insight")).toHaveText("Insight saved.");
      await expect(insight).toBeHidden();
      const reopened = await form(owner, "Save insight");
      await expect(reopened.getByRole("textbox", { name: "Insight", exact: true })).toBeEnabled();
      await expect(reopened.getByRole("textbox", { name: "Insight", exact: true })).toHaveValue("");
      await owner.unroute("**/*save_private_insight*");
    }
    const uncertainty = await form(owner, "Record claim");
    await uncertainty.getByLabel("Claim body").fill(`Omitted perspective ${unique} ${"x".repeat(inputBudget + 1)}`);
    await uncertainty.getByLabel("Contribution form").selectOption({ label: "Opinion" });
    await uncertainty.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    await commit(owner, uncertainty, "Record claim");
    const summary = await form(owner, "Generate summary");
    await summary.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    await summary.getByRole("checkbox", { name: `Attach material: ${memoTitle}`, exact: true }).check();
    await submitForm(owner, summary, "Generate summary", jobCommit("generate_sharing_summary"));
    await expect(owner.getByRole("heading", { name: "AI summary 1", exact: true })).toBeVisible();
    await expect(partialPerspectiveNotice(privatePanel(owner).getByRole("listitem").filter({ has: owner.getByRole("heading", { name: "AI summary 1", exact: true }) }))).toContainText("Some perspectives are missing.");
    // Insight 1's own share opens its preview in the panel; the member's other items are only offered there (`Also share`), unchecked.
    const shareInsight = shareItem(privatePanel(owner), "Share insight 1");
    await shareInsight.click();
    const preview = sharingPreview(privatePanel(owner));
    await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeVisible();
    await expect(preview).toContainText(chosenInsight);
    await expect(preview).toContainText("Not shared:");
    await expect(preview).toContainText("2 private Q&A turns");
    await expect(preview).toContainText("1 insight");
    await expect(preview).toContainText("1 summary");
    await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(0);
    for (const other of ["Select Q&A 1 for sharing", "Select Q&A 2 for sharing", "Select insight 2 for sharing", "Select summary 1 for sharing"]) {
      await expect(alsoShare(preview, other)).toBeEnabled();
      await expect(alsoShare(preview, other)).not.toBeChecked();
    }
    await expect(alsoShare(preview, "Select insight 1 for sharing")).toHaveCount(0);
    await expect(permissionRow(preview, "Scope")).toHaveText("This topic"); await expect(permissionRow(preview, "Permission")).toHaveText("Read");
    // Cancel and Escape close it and return the focus to the share that opened it; opened again it holds that insight alone again.
    await preview.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect(preview).toHaveCount(0);
    await expect(shareInsight).toBeFocused();
    await shareInsight.click();
    await expect(preview.getByRole("heading", { name: "Review before sharing", exact: true })).toBeFocused();
    await preview.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(shareInsight).toBeFocused();
    await shareInsight.click();
    await expect(preview).toContainText(chosenInsight);
    await expect(preview).not.toContainText(omittedInsight);
    await expect(alsoShare(preview, "Select insight 2 for sharing")).not.toBeChecked();
    await chooseRecipients(owner, ["tracer_observer"]);
    // An earlier allowed preview must not authorize changed recipients or selections.
    await expect(preview.getByRole("button", { name: "Share", exact: true })).toBeEnabled();
    let releasePreview!: () => void;
    const previewGate = new Promise<void>(resolve => { releasePreview = resolve; });
    const delayedPreview = owner.waitForRequest(request => request.url().includes("preview_sharing"));
    let staleCommits = 0;
    const countStaleCommit = (request: { url(): string }) => { if (request.url().includes("share_selected_items")) staleCommits += 1; };
    owner.on("request", countStaleCommit);
    await owner.route("**/*preview_sharing*", async route => { await previewGate; await route.continue(); });
    try {
      await preview.getByRole("checkbox", { name: "tracer_consultant", exact: true }).check();
      await delayedPreview;
      const staleShare = preview.getByRole("button", { name: "Share", exact: true });
      await expect(staleShare).toBeDisabled();
      await staleShare.dispatchEvent("click");
      await alsoShare(preview, "Select insight 2 for sharing").check();
      await expect(staleShare).toBeDisabled();
      await staleShare.dispatchEvent("click");
      expect(staleCommits).toBe(0);
    } finally { releasePreview(); }
    await expect(preview).toContainText(omittedInsight);
    await expect(preview.getByRole("button", { name: "Share", exact: true })).toBeEnabled();
    await owner.unroute("**/*preview_sharing*");
    owner.off("request", countStaleCommit);
    await alsoShare(preview, "Select insight 2 for sharing").uncheck();
    // A press while the open preview is read again is kept until that read returns: the same preview is shared once (two presses, one request),
    // and a stopped share leaves nothing behind.
    await chooseRecipients(owner, ["tracer_consultant"]);
    // A recipient switched off and on again while the read is held ends the press: nothing is sent.
    expect(await pressDuringRead(owner, consultant, `Wake zero ${unique}`, "same", 1, true)).toBe(0);
    await expect(preview).toBeVisible();
    const sameShares = await pressDuringRead(owner, consultant, `Wake one ${unique}`, "same", 2);
    expect(sameShares).toBe(1);
    await expect(sharingOutcome(owner).and(owner.getByRole("status"))).toHaveText("Shared.");
    await expect(preview).toHaveCount(0);
    await stopShare(owner, chosenInsight, "tracer_consultant");
    // A different preview shares nothing, says so once and keeps Share usable; the next press shares what is then shown.
    await shareInsight.click();
    await chooseRecipients(owner, ["tracer_observer"]);
    const changedShares = await pressDuringRead(owner, consultant, `Wake two ${unique}`, "changed", 1);
    expect(changedShares).toBe(0);
    const pressChanged = "The preview changed while you pressed Share, so nothing was shared. Review the updated preview and press Share again.";
    await expect(preview.getByRole("alert").filter({ hasText: pressChanged })).toHaveCount(1);
    await expect(sharingOutcome(owner)).toHaveCount(0);
    await expect(preview.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
    // The sentence goes with the first edit and does not come back when the edit is undone.
    const extra = preview.getByRole("checkbox", { name: "tracer_consultant", exact: true });
    await extra.check();
    await expect(preview.locator("#sharing-press-changed")).toHaveCount(0);
    await extra.uncheck();
    await expect(preview.locator("#sharing-press-changed")).toHaveCount(0);
    await owner.waitForTimeout(500);
    await expect(preview.locator("#sharing-press-changed")).toHaveCount(0);
    await expect(preview.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
    await confirmShare(owner);
    await reloadWorkbench(observer);
    const received = observer.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received).toContainText(chosenInsight);
    await expect(received.getByRole("article")).toHaveCount(1);
    const privateValues = [omittedInsight, ...questions, sessionId, memoTitle, memoBody, material.target_id, recordTail(material.target_id), freshPrivateTitle, freshPrivateBody];
    await noLeaks(observer, privateValues);

    await shareItem(privatePanel(owner), "Share summary 1").click();
    await chooseRecipients(owner, ["tracer_observer", "tracer_consultant"]);
    await expect(preview).toContainText("Sharing blocked");
    await expect(preview).toContainText(memoTitle);
    const share = preview.getByRole("button", { name: "Share", exact: true });
    await expect(share).toHaveAttribute("aria-disabled", "true");
    await expect(share).toHaveAttribute("aria-describedby", "sharing-reason");
    let attemptedCommits = 0;
    const listener = (request: { url(): string }) => { if (request.url().includes("share_selected_items")) attemptedCommits += 1; };
    owner.on("request", listener);
    // Exercise the handler guard despite Playwright treating aria-disabled as
    // non-actionable; the request-count assertion still requires zero commits.
    await share.click({ force: true });
    await preview.getByRole("button", { name: "Remove tracer_observer from recipients", exact: true }).click();
    await expect(preview).not.toContainText("Sharing blocked");
    // The remaining recipient owns the restricted input, so the derivative becomes shareable.
    await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(1);
    await expect(preview.getByRole("checkbox", { name: "tracer_consultant", exact: true })).toBeChecked();
    await expect(preview).toContainText("All recipients can access every input of the selected content.");
    await expect(share).not.toHaveAttribute("aria-disabled");
    owner.off("request", listener);
    expect(attemptedCommits).toBe(0);
    await preview.getByRole("button", { name: "Back to edit", exact: true }).click();
    await observer.reload(); await ready(observer); await noLeaks(observer, privateValues);

    await stopShare(owner, chosenInsight, "tracer_observer");
    await reloadWorkbench(observer);
    await expect(received).toContainText("Nothing has been shared with you in this topic.");
    await noLeaks(observer, [chosenInsight, ...privateValues]);

    // The memo's owner grants the observer a separate share, leaving the owner share active.
    await consultant.reload(); await ready(consultant);
    await consultant.locator(`#${recordAnchor("share-material", material.target_id)}`).click();
    await chooseRecipients(consultant, ["tracer_observer"]); await confirmShare(consultant);
    await owner.reload(); await ready(owner);
    await openPrivatePanel(owner);
    await shareItem(privatePanel(owner), "Share summary 1").click();
    await chooseRecipients(owner, ["tracer_observer"]);
    await expect(preview).toContainText("All recipients can access every input");
    await confirmShare(owner);
    await reloadWorkbench(observer);
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toBeVisible();
    await expect(partialPerspectiveNotice(received)).toContainText("Some perspectives are missing.");
    await expect(sharedMaterialMetadata(received)).toContainText(memoLocation);
    await expect(sharedMaterialMetadata(received)).toContainText(memoRevision);
    await expect(sharedMaterialMetadata(received)).toContainText("2026-10-01");

    // Membership notifications invalidate both outgoing recipients and incoming shares.
    await openPrivatePanel(consultant);
    const consultantShares = privatePanel(consultant).getByRole("region", { name: "Your shares", exact: true });
    const observerGrant = consultantShares.getByRole("listitem").filter({ hasText: memoBody }).filter({ hasText: "tracer_observer" });
    await expect(observerGrant).toHaveCount(1);
    membership("remove", "tracer_observer");
    await expect(observerGrant).toHaveCount(0);
    membership("admit", "tracer_observer");
    await expect(observerGrant).toHaveCount(1);
    await expect(sharedMaterialMetadata(received)).toContainText(memoLocation);
    membership("remove", "tracer_consultant");
    const ownerReceived = owner.getByRole("region", { name: "Shared with you", exact: true });
    await expect(sharedMaterialMetadata(ownerReceived)).toHaveCount(0);
    membership("admit", "tracer_consultant");
    await expect(sharedMaterialMetadata(ownerReceived)).toContainText(memoLocation);
    await expect(sharedMaterialMetadata(received)).toContainText(memoLocation);
    await stopShare(consultant, memoBody, "tracer_observer");
    await expect(consultant.locator(`#${recordAnchor("material", material.target_id)}`)).toContainText("Only me · shared with tracer_owner");
    await expect(consultant.locator(`#${recordAnchor("material", material.target_id)}`)).not.toContainText("tracer_observer");
    await reloadWorkbench(observer);
    await expect(received.getByRole("heading", { name: "AI summary shared by tracer_owner", exact: true })).toHaveCount(0);
    await expect(observer.locator(`#${recordAnchor("material", material.target_id)}`)).toHaveCount(0);
    await noLeaks(observer, [memoTitle, memoBody, material.target_id, recordTail(material.target_id), ...questions, sessionId, omittedInsight]);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

/** Registers a topic-wide material as `page`'s member: a change of the topic that wakes every open sharing preview. */
async function registerTopicMaterial(page: Page, title: string) {
  const registration = await form(page, "Register material");
  await registration.getByLabel("Material title").fill(title);
  await registration.getByLabel("Material file").setInputFiles({ name: "wake.md", mimeType: "text/markdown", buffer: Buffer.from(`Wake ${title}`) });
  await registration.getByLabel("Audience").selectOption({ label: "Topic members" });
  await commit(page, registration, "Register material");
}

/**
 * With `owner`'s preview open and sharable, holds its next read, makes the preview read again (`same`: the live connection's access
 * recheck frame, which changes nothing; `changed`: `other` registers a topic material, which moves the versions the preview rests on),
 * presses `Share` `presses` times while that read is held, then releases the real answer.
 * With `restore`, the consultant recipient is switched off and on again while the read is held. Returns how many `share_selected_items` requests the owner's page sent; the page has settled by then.
 */
async function pressDuringRead(owner: Page, other: Page, title: string, answer: "same" | "changed", presses: number, restore = false): Promise<number> {
  const preview = sharingPreview(privatePanel(owner));
  const share = preview.getByRole("button", { name: "Share", exact: true });
  await expect(share).not.toHaveAttribute("aria-disabled");
  const gate = Promise.withResolvers<void>();
  const pattern = "**/*preview_sharing*";
  let commits = 0;
  const count = (request: { method(): string; url(): string }) => { if (request.method() === "POST" && request.url().includes("share_selected_items")) commits += 1; };
  owner.on("request", count);
  await owner.route(pattern, async route => {
    const response = await route.fetch();
    await gate.promise;
    await route.fulfill({ response });
  });
  try {
    const reread = owner.waitForRequest(request => request.url().includes("preview_sharing"));
    if (answer === "same") await reconnect(owner); else await registerTopicMaterial(other, title);
    await reread;
    await expect(sharingReason(preview)).toHaveText("The topic changed; this preview is being updated before you can share.");
    await expect(share).toHaveAttribute("aria-disabled", "true");
    for (let press = 0; press < presses; press += 1) await share.click({ force: true });
    if (restore) {
      const recipient = preview.getByRole("checkbox", { name: "tracer_consultant", exact: true });
      await recipient.uncheck();
      await recipient.check();
    }
    // Nothing is sent while the read is open.
    await owner.waitForTimeout(500);
    expect(commits).toBe(0);
  } finally {
    gate.resolve();
  }
  try {
    if (restore) {
      await expect(sharingReason(preview)).not.toHaveText("The topic changed; this preview is being updated before you can share.");
      await expect(share).not.toHaveAttribute("aria-disabled");
    } else if (answer === "same") await expect(preview).toHaveCount(0);
    else await expect(preview.locator("#sharing-press-changed")).toBeVisible();
    await owner.waitForTimeout(500);
  } finally {
    owner.off("request", count);
    await owner.unroute(pattern);
  }
  return commits;
}

async function chooseRecipients(page: Page, handles: string[]) {
  const preview = sharingPreview(page);
  await expect(permissionPanel(preview)).toBeVisible();
  for (const handle of ["tracer_owner", "tracer_observer", "tracer_consultant"]) {
    const checkbox = preview.getByRole("checkbox", { name: handle, exact: true });
    if (await checkbox.count()) await checkbox.setChecked(handles.includes(handle));
  }
  await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(handles.length);
}
async function confirmShare(page: Page) {
  const preview = sharingPreview(page);
  await expect(preview.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
  await preview.getByRole("button", { name: "Share", exact: true }).click();
  await expect(sharingOutcome(page).and(page.getByRole("status"))).toHaveText("Shared.");
  await expect(preview).toHaveCount(0);
}
async function stopShare(page: Page, body: string, recipient: string) {
  // A live access recheck (a membership change) mounts the topic's frame again, and the private panel starts closed on every mount:
  // the member's own shares are in it, so it is opened (again) before they are used.
  await openPrivatePanel(page);
  const own = privatePanel(page).getByRole("region", { name: "Your shares", exact: true });
  const record = own.getByRole("listitem").filter({ hasText: body }).filter({ hasText: recipient });
  await record.getByRole("button", { name: "Stop sharing", exact: true }).click();
  await expect(own).toContainText("Content already read is not recalled.");
  await own.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
  await expect(record).toHaveCount(0);
}
