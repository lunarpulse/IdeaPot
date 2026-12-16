import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  commit, decisionChangeHeading, decisionPanel as panel, expectActionAllowed, expectDecisionOrder, expectTopicVersion, form, goToArea, hydrated, keyQuestions, latestCheck, materialBody, materialAction,
  openEvidence, openUnderstanding, readAgainButton, readyWorkbenchCursor, recordAnchor, shownTopicVersion, signIn, submitForm, topicCommit, understanding, versionReason, workbench, workbenchRoot,
  answerQuestion, fillCheckReason,
} from "./support";
import type { TopicArea } from "./support";

declare global { interface Window { staleMarker?: string } }

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
/** The topic's four screens; a leak check that read the whole topic page reads each of them. */
const pilotMemo = "Pilot prep meeting memo";
const versionedMemo = "Versioned memo";
const areas: TopicArea[] = ["overview", "evidence", "understanding", "decision"];

test("open material bodies track returned versions, retain historical pins and recover automatically", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-stale-detail-"));
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  let releaseParent = () => {};
  let releaseDetail = () => {};
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = [{ key: `detail-${unique}`, owner: handles[0], title: `Material detail ${unique}`, purpose: "Review material versions", members: [handles[1]], related: [{ handle: handles[0], reason: "Maintains the memo" }] }];
    fixture.data_processing.approved_topics = [fixture.topics[0].key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
    const topic = seeded.topics[0].topic_id;
    const material = workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "memo.md", title: versionedMemo, body: "# Body v1", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null, waitHydrated: false });
      await openEvidence(page, topic, null);
      await hydrated(workbenchRoot(page));
    }
    const [currentPage, pinnedPage] = pages;
    const current = currentPage.locator(`#${recordAnchor("material", material)}`);
    const pinned = pinnedPage.locator(`#${recordAnchor("material", material)}`);
    const header = (version: number) => current.getByText(new RegExp(`^${handles[0]} · Version ${version} · `));
    await materialAction(current, "Open material", { title: versionedMemo }).click();
    await pinned.getByText("Version history", { exact: true }).click();
    await pinned.getByRole("button", { name: "Open version 1", exact: true }).click();
    for (const record of [current, pinned]) {
      await expect(materialBody(record)).toHaveText("# Body v1");
      await expect(record.getByText("Showing version 1 (current).", { exact: true })).toBeVisible();
    }
    const parentGate = new Promise<void>(resolve => { releaseParent = resolve; });
    const detailGate = new Promise<void>(resolve => { releaseDetail = resolve; });
    let capturedDetail = () => {};
    const detailCaptured = new Promise<void>(resolve => { capturedDetail = resolve; });
    await currentPage.route("**/*read_topic_workbench*", async route => {
      await parentGate;
      await route.continue();
    });
    await currentPage.route("**/*read_workbench_material_state_reflected*", async route => {
      const response = await route.fetch();
      capturedDetail();
      await detailGate;
      await route.fulfill({ response });
    });
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 1, filename: "memo.md", body: "# Body v2", reason: "Second body" } });
    await detailCaptured;
    await expect(header(1)).toBeVisible();
    releaseDetail();
    // The detail response is newer than the deliberately held parent snapshot.
    await expect(materialBody(current)).toHaveText("# Body v2");
    await expect(current.getByText("Showing version 2 (current).", { exact: true })).toBeVisible();
    await expect(header(1)).toBeVisible();
    await expect(materialBody(pinned)).toHaveText("# Body v1");
    await expect(pinned.getByText("Showing version 1; the current version is 2.", { exact: true })).toBeVisible();
    releaseParent();
    await currentPage.unroute("**/*read_topic_workbench*");
    await currentPage.unroute("**/*read_workbench_material_state_reflected*");
    await expect(header(2)).toBeVisible();
    await currentPage.route("**/*read_workbench_material_state_reflected*", route => route.abort("failed"));
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 2, filename: "memo.md", body: "# Body v3", reason: "Third body" } });
    await expect(header(3)).toBeVisible();
    await expect(current.getByRole("alert")).toHaveText("Material unavailable");
    await currentPage.unroute("**/*read_workbench_material_state_reflected*");
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 3, filename: "memo.md", body: "# Body v4", reason: "Fourth body" } });
    await expect(header(4)).toBeVisible();
    await expect(materialBody(current)).toHaveText("# Body v4");
    await expect(current.getByText("Showing version 4 (current).", { exact: true })).toBeVisible();
    await expect(current.getByRole("alert")).toHaveCount(0);
    await expect(materialBody(pinned)).toHaveText("# Body v1");
    await expect(pinned.getByText("Showing version 1; the current version is 4.", { exact: true })).toBeVisible();
  } finally {
    releaseParent();
    releaseDetail();
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

test("material revisions invalidate only this topic's evidence, understanding and open consensus preview", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-stale-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Stale ${key} ${unique}`, purpose: "Review changed evidence", members: handles.slice(1), related: handles.map(handle => ({ handle, reason: "Reviews pilot scope" })) }));
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
    const topic = seeded.topics.find((value: { key: string }) => value.key === `a-${unique}`).topic_id;
    const other = seeded.topics.find((value: { key: string }) => value.key === `b-${unique}`).topic_id;
    const material = workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "memo.md", title: pilotMemo, body: "# Original memo", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    for (const version of [1, 2]) workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version, filename: "memo.md", body: `# Memo version ${version + 1}`, reason: `Preparation ${version + 1}` } });
    for (const evidence of [[{ material_id: material, version: 3 }], []]) workbench(directory, topic, handles[0], { RecordClaim: { body: evidence.length ? "Dependent pilot claim" : "Independent pilot claim", form: "Claim", state: "Uncertainty", evidence, condition: null, scope: null, review_result: null } });
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!, { defaultTimeout: null, waitHydrated: false });
      await openUnderstanding(page, topic, null);
      await hydrated(understanding(page));
    }
    const [owner, member, consultant] = pages;
    const question = `What is the pilot scope ${unique}?`;
    await openUnderstanding(member, other, null);
    await addQuestion(member, question);
    await align(member, question, "Other topic answer", "Other topic reason");
    // The check record's outcome line (the member's row in the table of members names the same state without the record's full stop).
    const otherAligned = await latestCheck(member).locator("p").first().innerText();
    expect(otherAligned).toMatch(/^Aligned at Topic v\d+\.$/);
    await openUnderstanding(member, topic, null);
    await addQuestion(owner, question);
    await expect(keyQuestions(understanding(owner)).filter({ hasText: question })).toBeVisible();
    const preparedVersion = await shownTopicVersion(understanding(owner));
    for (const page of pages) {
      await expect(keyQuestions(understanding(page)).filter({ hasText: question })).toBeVisible();
      await goToArea(page, "decision");
      await expectTopicVersion(panel(page), preparedVersion);
    }
    const propose = await form(panel(owner), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill("Run the bounded pilot");
    await submitForm(owner, propose, "Propose decision wording", topicCommit("agreement"));
    for (const page of pages) await expect(panel(page).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    const privateAnswer = `Private answer ${unique}`;
    const privateReason = `Private check reason ${unique}`;
    for (const page of pages) {
      await goToArea(page, "understanding");
      await align(page, question, page === member ? privateAnswer : "Only reversible pilot work", page === member ? privateReason : "Reviewed scope");
      await goToArea(page, "decision");
      await agree(page);
    }
    await expect(panel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    const before = await shownTopicVersion(panel(member));
    await panel(member).getByRole("button", { name: "Preview official content", exact: true }).click();
    await expect(member.getByRole("region", { name: "Official content preview" })).toBeVisible();
    await member.evaluate(() => { window.staleMarker = "retained"; });
    await goToArea(owner, "evidence");
    const record = owner.locator(`#${recordAnchor("material", material)}`);
    const revision = await form(record, "Register new version", { title: pilotMemo });
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Revised pilot scope version four") });
    const reason = "The pilot now excludes irreversible operations";
    await versionReason(revision, { title: pilotMemo }).fill(reason);
    await submitForm(owner, revision, "Register new version", topicCommit("workbench"));
    const current = before + 1;
    await expect(panel(member).getByRole("heading", { name: decisionChangeHeading(current), exact: true })).toBeVisible();
    await expectDecisionOrder(member, decisionChangeHeading(current));
    await expect(panel(member)).toContainText(`“Pilot prep meeting memo” changed from v3 to v4`);
    await expect(panel(member)).toContainText(reason);
    await expect(panel(member).getByRole("alert")).toContainText(`This preview is no longer valid: the topic context changed to Topic v${current}`);
    await expect(panel(member).getByRole("alert")).toBeFocused();
    await expect(panel(member).getByRole("button", { name: "Preview official content", exact: true })).toHaveAttribute("aria-disabled", "true");
    for (const handle of handles) await expect(panel(member).getByRole("row").filter({ hasText: handle })).toContainText(`Not stated at Topic v${current} (earlier: Agree (v1) at Topic v${before})`);
    await panel(member).getByText("Statement history", { exact: true }).click();
    for (const handle of handles) await expect(panel(member).getByText(`${handle}: Agree (v1)`, { exact: true })).toBeVisible();
    // The member's page keeps the decision area and its invalidated preview open (leaving the area would unmount the panel); a second
    // page of the member's session reads and works on the understanding and evidence areas.
    const memberWork = await contexts[1].newPage();
    await openUnderstanding(memberWork, topic);
    await expect(understanding(memberWork)).toContainText(`No longer current: “Pilot prep meeting memo” changed from v3 to v4 at Topic v${current}. Reason: ${reason}.`);
    await expect(understanding(memberWork)).toContainText(`Check your understanding again at Topic v${current}; only this topic's key questions need re-checking.`);
    await goToArea(memberWork, "evidence");
    const dependent = memberWork.locator("li.claim-record").filter({ has: memberWork.getByRole("heading", { name: "Dependent pilot claim", exact: true }) });
    await expect(dependent).toContainText("Pilot prep meeting memo v3 (now v4)");
    await expect(dependent).toContainText("Not current: cited evidence changed after this claim was recorded. Review needed.");
    const independent = memberWork.locator("li.claim-record").filter({ has: memberWork.getByRole("heading", { name: "Independent pilot claim", exact: true }) });
    await expect(independent).not.toContainText("Not current:");
    expect(await member.evaluate(() => window.staleMarker)).toBe("retained");
    await goToArea(memberWork, "understanding");
    await align(memberWork, question, privateAnswer, privateReason);
    await agree(member);
    await expect(panel(member).getByRole("status").filter({ hasText: /^Not consensus —/ })).toContainText("1 agree, 2 not stated");
    await goToArea(memberWork, "evidence");
    const review = await form(dependent, "Review claim");
    await review.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await review.getByLabel("Review result", { exact: true }).fill("Reviewed current memo");
    await commit(memberWork, review, "Review claim");
    await expect(dependent).not.toContainText("Not current:");
    await expect(dependent).toContainText("Pilot prep meeting memo v4");
    for (const page of [owner, consultant]) {
      await goToArea(page, "understanding");
      await align(page, question, "Reviewed version four scope", "Reviewed changed evidence");
      await goToArea(page, "decision");
      await agree(page);
    }
    await expect(panel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await expect(panel(member).getByRole("heading", { name: /^Changed at Topic v\d+: re-check before you state$/ })).toHaveCount(0);
    await expectDecisionOrder(member, null);
    await expect(member.getByRole("region", { name: "Official content preview" })).toHaveCount(0);
    const invalidation = panel(member).getByRole("alert");
    const previewOpener = panel(member).getByRole("button", { name: "Preview official content", exact: true });
    await expect(invalidation).toContainText(`This preview is no longer valid: the topic context changed to Topic v${current}`);
    await expect(previewOpener).toHaveAttribute("aria-disabled", "true");
    await expect(previewOpener).toHaveAccessibleDescription(/Close the invalidated preview before opening a new preview\./);
    await previewOpener.click({ force: true });
    await expect(invalidation).toBeVisible();
    await expect(member.getByRole("region", { name: "Official content preview" })).toHaveCount(0);
    await invalidation.press("Escape");
    await expect(invalidation).toHaveCount(0);
    await expect(previewOpener).toBeFocused();
    await expectActionAllowed(previewOpener);
    await previewOpener.click();
    await expect(member.getByRole("region", { name: "Official content preview" })).toBeVisible();
    const statement = await form(panel(owner), "Your statement");
    await statement.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Dissent");
    await statement.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
    await statement.getByLabel("Reason", { exact: true }).fill("Reconsidering the pilot");
    await submitForm(owner, statement, "Submit statement", topicCommit("agreement"));
    await expect(invalidation).toContainText("consensus was lost");
    await expect(invalidation).not.toContainText("the topic context changed");
    await agree(owner);
    await expect(panel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    await expect(invalidation).toContainText("consensus was lost");
    await expect(previewOpener).toHaveAttribute("aria-disabled", "true");
    await invalidation.getByRole("button", { name: "Close", exact: true }).click();
    await expect(previewOpener).toBeFocused();
    await previewOpener.click();
    await expect(member.getByRole("region", { name: "Official content preview" })).toBeVisible();
    const wording = await form(panel(owner), "Revise wording");
    await wording.getByLabel("Decision wording", { exact: true }).fill("Run only the reversible bounded pilot");
    await wording.getByLabel("Reason for revision", { exact: true }).fill("Clarify the approved boundary");
    await submitForm(owner, wording, "Revise wording", topicCommit("agreement"));
    await expect(invalidation).toContainText("the decision wording changed");
    await expect(invalidation).not.toContainText("the topic context changed");
    await invalidation.press("Escape");
    await expect(previewOpener).toBeFocused();
    for (const page of [owner, consultant]) {
      for (const area of areas) {
        await goToArea(page, area);
        for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) for (const secret of [privateAnswer, privateReason]) expect(surface).not.toContain(secret);
      }
    }
    const history = memberWork.locator(`#${recordAnchor("material", material)}`);
    await history.getByText("Version history", { exact: true }).click();
    await history.getByRole("button", { name: "Open version 3", exact: true }).click();
    await expect(history.locator("pre")).toHaveText("# Memo version 3");
    await expect(history.getByText("Showing version 3; the current version is 4.", { exact: true })).toBeVisible();
    for (const page of [member, owner]) await goToArea(page, "understanding");
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 4, filename: "memo.md", body: "# Memo version five", reason: "Second scope revision" } });
    await expect(understanding(member)).toContainText(`Check your understanding again at Topic v${current + 1}; only this topic's key questions need re-checking.`);
    await expect(understanding(member)).toContainText(`No longer current: “Pilot prep meeting memo” changed from v4 to v5 at Topic v${current + 1}. Reason: Second scope revision.`);
    await expect(understanding(owner)).toContainText(`No longer current: “Pilot prep meeting memo” changed from v4 to v5 at Topic v${current + 1}. Reason: Second scope revision.`);
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 5, filename: "memo.md", body: "# Memo version six", reason: "Third scope revision" } });
    await expect(understanding(member)).toContainText(`Check your understanding again at Topic v${current + 2}; only this topic's key questions need re-checking.`);
    await expect(understanding(member)).toContainText(`No longer current: “Pilot prep meeting memo” changed from v4 to v5 at Topic v${current + 1}. Reason: Second scope revision.`);
    await expect(history.locator("pre")).toHaveText("# Memo version 3");
    await expect(history.getByText("Showing version 3; the current version is 6.", { exact: true })).toBeVisible();
    await openUnderstanding(member, other, null);
    await expect(understanding(member).getByRole("article").getByText(otherAligned, { exact: true })).toBeVisible();
    await expect(understanding(member)).not.toContainText("No longer current:");
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});
test("new-version drafts keep their inputs across validation errors and stale-version conflicts", async ({ browser }) => {
  test.setTimeout(120_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-stale-draft-"));
  const context = await browser.newContext();
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = [{ key: `draft-${unique}`, owner: handles[0], title: `Stale draft ${unique}`, purpose: "Review changed evidence", members: [handles[1]], related: [{ handle: handles[0], reason: "Maintains the memo" }] }];
    fixture.data_processing.approved_topics = [fixture.topics[0].key];
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
    const topic = seeded.topics[0].topic_id;
    const material = workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "memo.md", title: pilotMemo, body: "# Original memo", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    const page = await context.newPage();
    await signIn(page, handles[0], passwords[0]!, { defaultTimeout: null, waitHydrated: false });
    await openEvidence(page, topic, null);
    await readyWorkbenchCursor(page);
    const record = page.locator(`#${recordAnchor("material", material)}`);
    const header = (version: number) => record.getByText(new RegExp(`^${handles[0]} · Version ${version} · `));
    await expect(header(1)).toBeVisible();
    const revision = await form(record, "Register new version", { title: pilotMemo });
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Draft version two") });
    await expect(revision.getByText("# Draft version two", { exact: true })).toBeVisible();
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    await expect(revision.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    await expect(versionReason(revision, { title: pilotMemo })).toHaveAttribute("aria-invalid", "true");
    await expect(versionReason(revision, { title: pilotMemo })).toHaveAccessibleDescription("Reason for new version is required");
    await expect(revision.getByText("# Draft version two", { exact: true })).toBeVisible();
    await expect(header(1)).toBeVisible();
    const reason = `Draft reason kept across conflict ${unique}`;
    await versionReason(revision, { title: pilotMemo }).fill(reason);
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 1, filename: "memo.md", body: "# Concurrent version two", reason: "Concurrent edit" } });
    await expect(header(2)).toBeVisible();
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    await expect(revision.getByRole("alert")).toHaveText("Not committed: Context changed since you loaded it; reload to compare. Your inputs are retained.");
    await expect(versionReason(revision, { title: pilotMemo })).toHaveValue(reason);
    await expect(revision.getByText("# Draft version two", { exact: true })).toBeVisible();
    await expect(header(2)).toBeVisible();
    // The form's own Read again (not the header's) keeps the draft and pins it to the current version.
    const reread = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
    await record.getByRole("button", { name: "Read again", exact: true }).click();
    // The next submission is built from the read that holds version 2: wait for that read before submitting.
    await (await reread).finished();
    await expect(versionReason(revision, { title: pilotMemo })).toHaveValue(reason);
    await submitForm(page, revision, "Register new version", topicCommit("workbench"));
    await expect(header(3)).toBeVisible();
    // The success closed the form; reopened, it starts empty.
    const revisionAgain = await form(record, "Register new version", { title: pilotMemo });
    await expect(versionReason(revisionAgain, { title: pilotMemo })).toHaveValue("");
    await record.getByText("Version history", { exact: true }).click();
    await expect(record).toContainText(`Reason: ${reason}`);
    await record.getByRole("button", { name: "Open version 3", exact: true }).click();
    await expect(materialBody(record)).toHaveText("# Draft version two");
    await expect(record.getByText("Showing version 3 (current).", { exact: true })).toBeVisible();
    const claim = await form(workbenchRoot(page), "Record claim");
    await claim.getByLabel("Claim body", { exact: true }).fill("Draft pinned to memo v3");
    await claim.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await claim.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await claim.getByRole("checkbox", { name: "Pilot prep meeting memo v3", exact: true }).check();
    workbench(directory, topic, handles[0], { ReviseMaterial: { material_id: material, version: 3, filename: "memo.md", body: "# Current version four", reason: "New evidence after draft" } });
    await expect(header(4)).toBeVisible();
    const pinnedEvidence = claim.getByRole("checkbox", { name: "Pilot prep meeting memo v3 (now v4)", exact: true });
    await expect(pinnedEvidence).toBeChecked();
    await expect(claim.getByRole("checkbox", { name: "Pilot prep meeting memo v4", exact: true })).toHaveCount(0);
    let submittedClaim: unknown;
    await page.route("**/*submit_workbench*", async route => {
      submittedClaim = route.request().postDataJSON();
      await route.continue();
    }, { times: 1 });
    await claim.getByRole("button", { name: "Record claim", exact: true }).click();
    await expect(claim.getByRole("alert")).toContainText("Context changed since you loaded it; reload to compare");
    expect(submittedClaim).toMatchObject({ request: { action: { RecordClaim: { evidence: [{ material_id: material, version: 3 }] } } } });
    // The rejected draft is still there, pinned to v3, until the explicit read again.
    await expect(claim.getByLabel("Claim body", { exact: true })).toHaveValue("Draft pinned to memo v3");
    await expect(pinnedEvidence).toBeChecked();
    await readAgainButton(page).click();
    // The form stays open and the draft is gone.
    await expect(claim).toBeVisible();
    await expect(claim.getByLabel("Claim body", { exact: true })).toHaveValue("");
    await expect(claim.getByRole("checkbox", { name: "Pilot prep meeting memo v4", exact: true })).not.toBeChecked();
    await claim.getByLabel("Claim body", { exact: true }).fill("Claim after explicit reload");
    await claim.getByRole("combobox", { name: "Contribution form", exact: true }).selectOption("Claim");
    await claim.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Uncertainty");
    await claim.getByRole("checkbox", { name: "Pilot prep meeting memo v4", exact: true }).check();
    await commit(page, claim, "Record claim");
    await expect(page.getByRole("heading", { name: "Claim after explicit reload", exact: true })).toBeVisible();
  } finally {
    await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});
async function addQuestion(page: Page, question: string) {
  const target = await form(understanding(page), "Add key question");
  await target.getByLabel("Key question", { exact: true }).fill(question);
  await submitForm(page, target, "Add key question", topicCommit("understanding"));
}
async function align(page: Page, question: string, answer: string, reason: string) {
  const target = await form(understanding(page), "Check understanding");
  await answerQuestion(target, question, answer);
  await fillCheckReason(target, reason);
  await submitForm(page, target, "Check understanding", topicCommit("understanding"));
}
async function agree(page: Page) {
  const target = await form(panel(page), "Your statement");
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
  await target.getByLabel("Reason", { exact: true }).fill("Reviewed the current context");
  await submitForm(page, target, "Submit statement", topicCommit("agreement"));
}
