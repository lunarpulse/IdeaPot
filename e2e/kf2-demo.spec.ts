import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { BrowserContext, Page } from "@playwright/test";
import {
  askSession, contextSummary, decisionChangeHeading, decisionPanel as panel, endpointCommit, expectActionAllowed, expectDecisionOrder, expectTopicVersion, form, goToArea, keyQuestions,
  materialAction, materialBody, memberRow, noLeaks, openSession, partialPerspectiveNotice, permissionRow, privatePanel, readyOverview, recheckNow, recordAnchor, reloadWorkbench, routes, shareItem,
  sharingPreview, signIn, stateCell, submitForm, topicCommit, topicVersion, understanding, understandingSummary, versionReason, workbenchRoot,
  answerQuestion, fillCheckReason,
} from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["jimin", "junho", "minseo"];
const passwords = [process.env.DEMO_JIMIN_PASSWORD, process.env.DEMO_JUNHO_PASSWORD, process.env.DEMO_MINSEO_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three DEMO account passwords");
const inputBudget = Number(process.env.IDEAPOT_CONTEXT_INPUT_BUDGET);
if (!Number.isSafeInteger(inputBudget) || inputBudget < 1 || inputBudget > 0xffff_ffff) {
  throw new Error("Set IDEAPOT_CONTEXT_INPUT_BUDGET to the e2e server's positive u32 budget");
}
const expect = baseExpect.configure({ timeout: 15_000 });
const materialPath = (name: string) => resolve(__dirname, "../demo/materials", name);

test("KF-2: three people review, privately explore, explicitly agree, then re-check changed evidence", async ({ browser }) => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-kf2-"));
  const contexts: BrowserContext[] = [];
  try {
    for (let member = 0; member < handles.length; member += 1) contexts.push(await browser.newContext());
    const unique = randomUUID();
    const key = `kf2-${unique}`;
    const title = `Pilot onboarding scope ${unique}`;
    const fixture = JSON.parse(readFileSync(resolve(__dirname, "../demo/fixture.json"), "utf8"));
    // Only identity, membership, relatedness and this run's processing approval are seeded.
    fixture.topics = [{ ...fixture.topics[0], key, title, materials: [] }];
    fixture.data_processing.approved_topics = [key];
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], {
      encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"],
    }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted the KF-2 topic");
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null });
      await expect(page.getByRole("heading", { name: "Topics", exact: true })).toBeVisible();
      await page.getByRole("link", { name: title, exact: true }).click();
      await page.waitForURL(`**/topic/${topic}`);
      await readyOverview(page);
      await expect(page.getByRole("heading", { name: title, exact: true })).toBeVisible();
    }
    const [jimin, junho, minseo] = pages;
    for (const related of fixture.topics[0].related) {
      await expect(jimin.getByText(`${related.handle}: ${related.reason}`, { exact: true })).toBeVisible();
    }
    await expect(contextSummary(jimin).getByText(fixture.topics[0].purpose, { exact: true })).toBeVisible();
    for (const page of pages) await goToArea(page, "evidence");

    const planTitle = "Pilot onboarding plan";
    const notesTitle = "Client interview notes";
    const plan = await registerMaterial(jimin, planTitle, "pilot-onboarding-plan.md");
    await expect(minseo.locator(`#${recordAnchor("material", plan)}`)).toBeVisible();
    const notes = await registerMaterial(minseo, notesTitle, "client-interview-notes.md");
    await reloadWorkbench(jimin);
    await reloadWorkbench(junho);
    await expect(junho.locator(`#${recordAnchor("material", notes)}`)).toBeVisible();
    for (const [id, filename, title] of [[plan, "pilot-onboarding-plan.md", planTitle], [notes, "client-interview-notes.md", notesTitle]]) {
      const record = jimin.locator(`#${recordAnchor("material", id)}`);
      await expect(record).toContainText("Version 1");
      await expect(record).toContainText("Topic members");
      await materialAction(record, "Open material", { title }).click();
      await expect(materialBody(record)).toHaveText(readFileSync(materialPath(filename), "utf8"));
      await materialAction(record, "Close material", { title }).click();
    }
    await expect(jimin.locator(`#${recordAnchor("material", plan)}`)).toContainText("jimin · Version 1");
    await expect(jimin.locator(`#${recordAnchor("material", notes)}`)).toContainText("minseo · Version 1");

    const claimBody = "A guided pilot for three teams is feasible if all can attend setup; self-service is outside the agreed scope.";
    const condition = "All three teams confirm guided-session availability";
    const claimForm = await form(workbenchRoot(junho), "Record claim");
    await claimForm.getByLabel("Claim body", { exact: true }).fill(claimBody);
    await claimForm.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await claimForm.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Conditional assumption");
    await claimForm.getByLabel("Valid scope", { exact: true }).fill("Guided pilot only");
    await claimForm.getByLabel("Confirmation condition", { exact: true }).fill(condition);
    await claimForm.getByLabel("Review result", { exact: true }).fill("Plan and synthetic interview notes reviewed; availability remains a condition.");
    for (const name of [planTitle, notesTitle]) await claimForm.getByRole("checkbox", { name: `${name} v1`, exact: true }).check();
    const claim = (await submitForm(junho, claimForm, "Record claim", topicCommit("workbench"))).target_id;
    const evidenceClaim = jimin.locator(`#${recordAnchor("claim", claim)}`);
    await expect(evidenceClaim).toContainText("junho");
    await expect(evidenceClaim).toContainText("Conditional assumption");
    await expect(evidenceClaim).toContainText(condition);
    await expect(evidenceClaim).toContainText("Guided pilot only");
    for (const name of [planTitle, notesTitle]) await expect(evidenceClaim).toContainText(`${name} v1`);

    // A relevant uncertainty cannot fit even before labels or other shared context.
    await reloadWorkbench(minseo);
    const uncertaintyForm = await form(workbenchRoot(minseo), "Record claim");
    await uncertaintyForm.getByLabel("Claim body", { exact: true }).fill(`Unattended setup remains unknown ${unique} ${"불".repeat(inputBudget + 1)}`);
    await uncertaintyForm.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Opinion");
    await uncertaintyForm.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    const uncertainty = (await submitForm(minseo, uncertaintyForm, "Record claim", topicCommit("workbench"))).target_id;
    const privateQuestion = `What uncertainty must we resolve before treating the guided pilot as feasible? ${unique}`;
    // The private AI section is part of the topic frame; asked from the overview, its record links lead to the evidence area.
    await goToArea(minseo, "overview");
    await openSession(minseo, "always");
    await expect(minseo.getByRole("button", { name: "Ask privately", exact: true })).toBeEnabled();
    await minseo.getByRole("textbox", { name: "Question", exact: true }).fill(privateQuestion);
    const [answerResponse] = await Promise.all([
      minseo.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai")),
      minseo.getByRole("button", { name: "Ask privately", exact: true }).click(),
    ]);
    expect(answerResponse.ok()).toBe(true);
    const session = await askSession<{ turns: { question: string; answer: { evidence: string[] } }[] }>(minseo, answerResponse);
    const turn = session.turns.find((entry: { question: string }) => entry.question === privateQuestion)!;
    expect(turn).toBeDefined();
    const answerMarker = turn.answer.evidence.find((value: string) => /^Synthetic answer marker [0-9a-f]{16}$/.test(value))!;
    expect(answerMarker).toBeDefined();
    const answer = minseo.getByRole("region", { name: "Private AI facilitation", exact: true }).getByRole("article").filter({ has: minseo.getByText(privateQuestion, { exact: true }) });
    await expect(answer.getByRole("heading", { name: "Private AI response", exact: true })).toBeVisible();
    await expect(answer.getByText(answerMarker, { exact: true })).toBeVisible();
    await expect(minseo.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
    const missing = partialPerspectiveNotice(answer);
    await expect(missing).toContainText("Some perspectives are missing.");
    await expect(missing).toContainText(/Records not reflected in this answer: .*1 uncertainty/);
    await expect(missing.getByRole("link", { name: "View uncertainty 1", exact: true })).toHaveAttribute("href", `${routes.evidence(topic)}#${recordAnchor("claim", uncertainty)}`);

    const insight = `Guided-session availability is a condition, not automatic approval of self-service. ${unique}`;
    const insightForm = await form(minseo, "Save insight");
    await insightForm.getByRole("textbox", { name: "Insight", exact: true }).fill(insight);
    await submitForm(minseo, insightForm, "Save insight", endpointCommit("save_private_insight"));
    await expect((await form(minseo, "Save insight")).getByRole("textbox", { name: "Insight", exact: true })).toHaveValue("");
    await expect(shareItem(privatePanel(minseo), "Share insight 1")).toBeVisible();
    for (const page of [jimin, junho]) {
      await reloadWorkbench(page);
      await noLeaks(page, [privateQuestion, answerMarker, insight]);
    }
    await shareItem(privatePanel(minseo), "Share insight 1").click();
    const sharing = sharingPreview(minseo);
    await expect(sharing.getByRole("heading", { name: "Selected content", exact: true })).toBeVisible();
    await expect(sharing).toContainText(insight);
    await expect(sharing).toContainText("Not shared: 1 private Q&A turn");
    await expect(sharing).not.toContainText(privateQuestion);
    await expect(sharing).not.toContainText(answerMarker);
    await expect(permissionRow(sharing, "Scope")).toHaveText("This topic");
    await expect(permissionRow(sharing, "Permission")).toHaveText("Read");
    await expect(sharing.getByRole("checkbox", { checked: true })).toHaveCount(0);
    for (const handle of ["jimin", "junho"]) await sharing.getByRole("checkbox", { name: handle, exact: true }).check();
    await expect(sharing.getByRole("checkbox", { checked: true })).toHaveCount(2);
    await expect(sharing.getByRole("checkbox", { name: "minseo", exact: true })).toHaveCount(0);
    await expect(sharing.getByRole("button", { name: "Share", exact: true })).not.toHaveAttribute("aria-disabled");
    await sharing.getByRole("button", { name: "Share", exact: true }).click();
    await expect(minseo.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
    await expect(sharing).toHaveCount(0);
    for (const page of [jimin, junho]) {
      await reloadWorkbench(page);
      await expect(page.getByRole("region", { name: "Shared with you", exact: true })).toContainText(insight);
      await noLeaks(page, [privateQuestion, answerMarker]);
    }

    const keyQuestion = `Does this allow self-service, and what changes if a team cannot attend guided setup? ${unique}`;
    await goToArea(jimin, "understanding");
    const add = await form(understanding(jimin), "Add key question");
    await add.getByLabel("Key question", { exact: true }).fill(keyQuestion);
    await submitForm(jimin, add, "Add key question", topicCommit("understanding"));
    await expect(keyQuestions(understanding(jimin)).getByText(keyQuestion, { exact: true })).toBeVisible();
    const version = await topicVersion(jimin);
    const answers = handles.map(handle => `No self-service approval; confirm availability or re-check scope. ${handle} ${unique}`);
    const reasons = handles.map(handle => `I understand the guided-only boundary. ${handle} ${unique}`);
    for (const [index, page] of pages.entries()) {
      await goToArea(page, "decision");
      await expectTopicVersion(panel(page), version);
      await goToArea(page, "understanding");
      await expect(keyQuestions(understanding(page)).getByText(keyQuestion, { exact: true })).toBeVisible();
      const check = await form(understanding(page), "Check understanding");
      await answerQuestion(check, keyQuestion, answers[index]);
      await expect(check.getByRole("checkbox", { name: `I don't understand this question: ${keyQuestion}`, exact: true })).not.toBeChecked();
      await fillCheckReason(check, reasons[index]);
      await submitForm(page, check, "Check understanding", topicCommit("understanding"));
      await expect(understandingSummary(page).getByText(`Aligned at Topic v${version}.`, { exact: true })).toBeVisible();
      await expect(understanding(page)).toContainText(reasons[index]);
    }
    const stance = await form(understanding(junho), "Record stance");
    await stance.getByRole("combobox", { name: "Position", exact: true }).selectOption("Oppose");
    await stance.getByRole("combobox", { name: "Visibility", exact: true }).selectOption({ label: "Topic members" });
    await stance.getByLabel("Reason", { exact: true }).fill("I understand the boundary but oppose proceeding without confirmed availability.");
    const stanceReason = "I understand the boundary but oppose proceeding without confirmed availability.";
    await submitForm(junho, stance, "Record stance", topicCommit("understanding"));
    await expect(understandingSummary(junho).getByText(`Aligned at Topic v${version}.`, { exact: true })).toBeVisible();
    // The shared stance is in junho's row of jimin's table: its own column, with its reason.
    const junhoRow = memberRow(understanding(jimin), "junho");
    await expect(stateCell(junhoRow, "Stance")).toHaveText("Oppose");
    await expect(stateCell(junhoRow, "Stance")).toHaveAttribute("data-state", "oppose");
    await expect(junhoRow).toContainText(stanceReason);
    for (const [index, page] of pages.entries()) {
      await noLeaks(page, answers.filter((_, other) => other !== index).concat(reasons.filter((_, other) => other !== index)));
    }

    const wording = "Run a reversible guided onboarding pilot for three teams; do not expand to self-service without a separate review.";
    const decisionConditions = "All three teams can attend guided setup; revisit scope if availability changes.";
    const decisionUncertainty = "No evidence yet that teams can complete setup unattended.";
    for (const page of pages) await goToArea(page, "decision");
    const propose = await form(panel(jimin), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill(wording);
    await propose.getByLabel("Conditions (optional)", { exact: true }).fill(decisionConditions);
    await propose.getByLabel("Known uncertainty (optional)", { exact: true }).fill(decisionUncertainty);
    await submitForm(jimin, propose, "Propose decision wording", topicCommit("agreement"));
    for (const page of pages) await expect(panel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    await expect(panel(jimin).getByText("Not consensus — of 3 related members: 3 not stated", { exact: true })).toBeVisible();
    const previewButton = panel(jimin).getByRole("button", { name: "Preview official content", exact: true });
    await expect(previewButton).toHaveAttribute("aria-disabled", "true");
    await expect(panel(jimin).getByRole("region", { name: "Official content preview", exact: true })).toHaveCount(0);
    for (const [index, page] of pages.entries()) {
      const statement = await form(panel(page), "Your statement");
      await expect(statement.getByRole("combobox", { name: "Statement on this decision", exact: true })).toHaveValue("");
      await statement.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
      await statement.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("RelatedMembers");
      await statement.getByLabel("Reason", { exact: true }).fill("I agree to the guided-only pilot under the availability condition.");
      await submitForm(page, statement, "Submit statement", topicCommit("agreement"));
      if (index === 0) {
        await expect(panel(jimin).getByText("Not consensus — of 3 related members: 1 agree, 2 not stated", { exact: true })).toBeVisible();
        await expect(previewButton).toHaveAttribute("aria-disabled", "true");
      }
      if (index === 1) {
        await expect(panel(jimin).getByText("Not consensus — of 3 related members: 2 agree, 1 not stated", { exact: true })).toBeVisible();
        await expect(previewButton).toHaveAttribute("aria-disabled", "true");
      }
    }
    await expect(panel(jimin).getByText("Consensus — all 3 related members agree to wording v1.", { exact: true })).toBeVisible();
    for (const handle of handles) await expect(panel(jimin).getByRole("row").filter({ hasText: handle })).toContainText("Agree (v1)");
    await expect(panel(jimin).getByRole("row").filter({ hasText: "jimin (you)" })).toContainText(`Aligned at Topic v${version}`);
    await expect(panel(jimin).getByRole("row").filter({ hasText: "junho" })).toContainText("Not shared with you");
    await expect(panel(jimin).getByRole("row").filter({ hasText: "minseo" })).toContainText("Not shared with you");
    await goToArea(junho, "understanding");
    await expect(understanding(junho).getByText("junho: Oppose", { exact: true })).toBeVisible();
    await expect(understandingSummary(junho).getByText(`Aligned at Topic v${version}.`, { exact: true })).toBeVisible();
    await expectActionAllowed(previewButton);
    await previewButton.click();
    const official = panel(jimin).getByRole("region", { name: "Official content preview", exact: true });
    await expect(official).toBeVisible();
    for (const content of [wording, decisionConditions, decisionUncertainty, `Topic v${version}`, "Conditions", "Uncertainty", "Agreed by", ...handles, "This preview does not formalize the decision."]) {
      await expect(official).toContainText(content);
    }

    // Keep the unanimous preview mounted: no reload or navigation may hide invalidation.
    await jimin.evaluate(value => { (window as Window & { kf2Document?: string }).kf2Document = value; }, unique);
    await goToArea(minseo, "evidence");
    const notesRecord = minseo.locator(`#${recordAnchor("material", notes)}`);
    const revision = await form(notesRecord, "Register new version", { title: notesTitle });
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles(materialPath("client-interview-notes-v2.md"));
    const changeReason = "Cedar can no longer attend guided setup and requests an asynchronous path.";
    await versionReason(revision, { title: notesTitle }).fill(changeReason);
    await submitForm(minseo, revision, "Register new version", topicCommit("workbench"));
    const staleHeading = panel(jimin).getByRole("heading", { name: /^Changed at Topic v\d+: re-check before you state$/ });
    await expect(staleHeading).toBeVisible();
    const current = Number((await staleHeading.innerText()).match(/Topic v(\d+)/)![1]);
    expect(current).toBeGreaterThan(version);
    // The change leads the decision area; the wording and the statement come before the context summary and the evidence.
    await expectDecisionOrder(jimin, decisionChangeHeading(current));
    await expect(panel(jimin)).toContainText(`“${notesTitle}” changed from v1 to v2`);
    await expect(panel(jimin)).toContainText(changeReason);
    await expect(panel(jimin).getByRole("alert")).toContainText(`This preview is no longer valid: the topic context changed to Topic v${current}`);
    await expect(previewButton).toHaveAttribute("aria-disabled", "true");
    expect(await jimin.evaluate(() => (window as Window & { kf2Document?: string }).kf2Document)).toBe(unique);
    for (const handle of handles) {
      await expect(panel(jimin).getByRole("row").filter({ hasText: handle })).toContainText(`Not stated at Topic v${current} (earlier: Agree (v1) at Topic v${version})`);
    }
    await expect(panel(jimin).getByRole("row").filter({ hasText: "jimin (you)" })).toContainText(`Aligned at Topic v${version}; the topic is now at v${current}`);
    await panel(jimin).getByText("Statement history", { exact: true }).click();
    for (const handle of handles) await expect(panel(jimin).getByText(`${handle}: Agree (v1)`, { exact: true })).toBeVisible();
    // jimin's check is from before the change: `Re-check now` opens the check on the understanding area, its first answer focused.
    await recheckNow(jimin);
    for (const [index, page] of pages.entries()) {
      await goToArea(page, "understanding");
      await expect(understanding(page)).toContainText(`No longer current: “${notesTitle}” changed from v1 to v2 at Topic v${current}. Reason: ${changeReason}.`);
      await expect(understanding(page)).toContainText(`Recorded for Topic v${version}; the topic is now at v${current}.`);
      await expect(understanding(page)).toContainText(`Check your understanding again at Topic v${current}`);
      await expect(understanding(page)).toContainText(reasons[index]);
    }
    await goToArea(jimin, "evidence");
    await expect(evidenceClaim).toContainText(`${notesTitle} v1 (now v2)`);
    await expect(evidenceClaim).toContainText(`${planTitle} v1`);
    await expect(evidenceClaim).toContainText("Not current: cited evidence changed after this claim was recorded. Review needed.");
    const oldNotes = jimin.locator(`#${recordAnchor("material", notes)}`);
    await expect(oldNotes).toContainText("minseo · Version 2");
    await oldNotes.getByText("Version history", { exact: true }).click();
    await oldNotes.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(materialBody(oldNotes)).toHaveText(readFileSync(materialPath("client-interview-notes.md"), "utf8"));
    await expect(oldNotes.getByText("Showing version 1; the current version is 2.", { exact: true })).toBeVisible();
    await oldNotes.getByRole("button", { name: "Open version 2", exact: true }).click();
    await expect(materialBody(oldNotes)).toHaveText(readFileSync(materialPath("client-interview-notes-v2.md"), "utf8"));
    for (const page of [jimin, junho]) await noLeaks(page, [privateQuestion, answerMarker]);
    for (const [index, page] of pages.entries()) {
      await goToArea(page, "understanding");
      await noLeaks(page, answers.filter((_, other) => other !== index).concat(reasons.filter((_, other) => other !== index)));
    }
  } finally {
    try { await Promise.all(contexts.map(context => context.close())); }
    finally { rmSync(directory, { recursive: true, force: true }); }
  }
});

async function registerMaterial(page: Page, title: string, filename: string): Promise<string> {
  const registration = await form(workbenchRoot(page), "Register material");
  await registration.getByLabel("Material title", { exact: true }).fill(title);
  await registration.getByLabel("Material file", { exact: true }).setInputFiles(materialPath(filename));
  await expect(registration.getByText(readFileSync(materialPath(filename), "utf8"), { exact: true })).toBeVisible();
  await registration.getByRole("combobox", { name: "Audience", exact: true }).selectOption({ label: "Topic members" });
  return (await submitForm(page, registration, "Register material", topicCommit("workbench"))).target_id;
}
