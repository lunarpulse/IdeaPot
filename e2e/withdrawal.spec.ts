import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import {
  decisionChangeHeading, decisionPanel as panel, expectDecisionOrder, expectTopicVersion, form, goToArea, jobDirectly, latestCheck, materialAction, materialState, openDecision, openPrivatePanel, openSession,
  privatePanel, ready, readyDecisionHydrated, recheckNow, sharingPreview, recordAnchor, recordTail, shownTopicVersion, signIn, submitForm, topicCommit,
  topicVersion as understandingVersion, understanding, workbench, workbenchRoot, limit,
  answerQuestion, fillCheckReason,
} from "./support";
import type { TopicArea } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
/** The topic's four screens; a check that read the whole topic page reads each of them. */
const areas: TopicArea[] = ["overview", "evidence", "understanding", "decision"];

test("withdrawal and original-location loss flag only this topic; private withdrawal and viewer limits do not imply rebuttal", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-withdrawal-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Withdrawal ${key} ${unique}`, purpose: "Review evidence availability without treating it as rebuttal", members: [handles[1]], related: handles.map(handle => ({ handle, reason: "Reviews evidence" })) }));
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env }));
    const topic = seeded.topics.find((value: { key: string }) => value.key === `a-${unique}`).topic_id;
    const other = seeded.topics.find((value: { key: string }) => value.key === `b-${unique}`).topic_id;
    const register = (title: string, audience = "Topic members") => workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "memo.md", title, body: `# ${title}`, audience, original_location: "https://example.test/original", source_revision: null, authored_at_micros: null } }).target_id;
    const withdrawnTitle = `Public withdrawn memo ${unique}`;
    const lostTitle = `Public unavailable memo ${unique}`;
    const privateTitle = `Private evidence title ${unique}`;
    const withdrawn = register(withdrawnTitle);
    const lost = register(lostTitle);
    const privateMaterial = register(privateTitle, "Only me");
    const cite = (body: string, material?: string) => workbench(directory, topic, handles[0], { RecordClaim: { body, form: "Claim", state: "Uncertainty", evidence: material ? [{ material_id: material, version: 1 }] : [], condition: null, scope: null, review_result: null } }).target_id;
    const dependent = cite("Claim citing withdrawn evidence", withdrawn);
    const lostClaim = cite("Claim citing unavailable evidence", lost);
    const privateClaim = cite("Claim citing restricted evidence", privateMaterial);
    const independent = cite("Independent claim");
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!, { waitHydrated: false });
    }
    const [owner, member] = pages;
    await openDecision(member, other, readyDecisionHydrated);
    await goToArea(member, "understanding");
    await addQuestion(member, "Unrelated topic question");
    await align(member, "Unrelated topic question");
    // The check record's outcome line (the member's row in the table of members names the same state without the record's full stop).
    const otherCheck = await latestCheck(member).locator("p").first().innerText();
    expect(otherCheck).toMatch(/^Aligned at Topic v\d+\.$/);
    // The decision panel refreshes after the commit; read the baseline from a settled page.
    await openDecision(member, other, readyDecisionHydrated);
    const otherVersion = await shownTopicVersion(panel(member));
    for (const page of pages) { await openDecision(page, topic, readyDecisionHydrated); }

    // A viewer is told only how many existing citations are inaccessible.
    await goToArea(member, "evidence");
    await expect(member.getByRole("region", { name: "Materials", exact: true }).getByText(limit, { exact: true })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`).getByText(limit, { exact: true })).toBeVisible();
    await onEveryArea(member, async () => {
      await expect(member.locator("body")).not.toContainText(privateTitle);
      const html = await member.content();
      expect(html).not.toContain(privateMaterial);
      expect(html).not.toContain(recordTail(privateMaterial));
    });
    await goToArea(member, "evidence");

    // Explicit sharing followed by stopping it recomputes the same limit, not a rebuttal.
    await goToArea(owner, "evidence");
    await owner.locator(`#${recordAnchor("share-material", privateMaterial)}`).click();
    const preview = sharingPreview(owner);
    await preview.getByRole("checkbox", { name: handles[1], exact: true }).check();
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    await expect(owner.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("material", privateMaterial)}`)).toBeVisible();
    await openPrivatePanel(owner);
    const ownShares = privatePanel(owner).getByRole("region", { name: "Your shares", exact: true });
    await ownShares.getByRole("listitem").filter({ hasText: privateTitle }).getByRole("button", { name: "Stop sharing", exact: true }).click();
    await ownShares.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
    await expect(owner.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("material", privateMaterial)}`)).toHaveCount(0);
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`).getByText(limit, { exact: true })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`)).toContainText("Uncertainty");
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`)).not.toContainText("Evidence withdrawn/unavailable");
    await onEveryArea(member, async () => {
      for (const text of [await member.content(), await member.locator("body").ariaSnapshot()]) {
        expect(text).not.toContain(privateTitle);
        expect(text).not.toContain(privateMaterial);
        expect(text).not.toContain(recordTail(privateMaterial));
      }
    });

    for (const page of pages) await goToArea(page, "understanding");
    await addQuestion(owner, "What remains independently reviewable?");
    for (const page of pages) await expect(understanding(page)).toContainText("What remains independently reviewable?");
    const aligned = await understandingVersion(owner);
    await goToArea(owner, "decision");
    await expectTopicVersion(panel(owner), aligned);
    const propose = await form(panel(owner), "Propose decision wording");
    await propose.getByLabel("Decision wording", { exact: true }).fill("Proceed only with reviewable evidence");
    await submitForm(owner, propose, "Propose decision wording", topicCommit("agreement"));
    // The confirmed proposal's wording is drawn before the pages move on.
    await expect(panel(owner).getByRole("heading", { name: /^Decision wording v1/ })).toBeVisible();
    // The proposed wording appears in each page's decision panel only after that page reads it; load every page fresh before stating.
    for (const page of pages) {
      await openDecision(page, topic, readyDecisionHydrated);
      await goToArea(page, "understanding");
      await align(page, "What remains independently reviewable?");
      await goToArea(page, "decision");
      await agree(page);
    }
    await expect(panel(member).getByRole("status").filter({ hasText: /^Consensus —/ })).toBeVisible();
    const before = await shownTopicVersion(panel(member));
    await panel(member).getByRole("button", { name: "Preview official content", exact: true }).click();
    await expect(member.getByRole("region", { name: "Official content preview", exact: true })).toBeVisible();
    // The member keeps the decision area, and its open preview, through the withdrawal made on the evidence area.
    await goToArea(owner, "evidence");
    const record = owner.locator(`#${recordAnchor("material", withdrawn)}`);
    // Before the withdrawal a new version is offered (the positive control for its absence below).
    await expect(materialAction(record, "Register a new version", { title: withdrawnTitle })).toBeVisible();
    const withdrawForm = await form(record, "Withdraw material", { title: withdrawnTitle });
    const reason = "The registrant no longer stands behind the original";
    await withdrawForm.getByLabel("Reason", { exact: true }).fill(reason);
    await withdrawForm.getByRole("button", { name: "Withdraw material", exact: true }).click();
    await expect(record).toContainText(`Withdrawn by ${handles[0]} on`);
    await expect(record).toContainText(reason);
    await expect(materialState(record)).toContainText("Withdrawn");
    await expect(materialAction(record, "Register a new version", { title: withdrawnTitle })).toHaveCount(0);
    await expect(panel(member).getByRole("heading", { name: decisionChangeHeading(before + 1), exact: true })).toBeVisible();
    await expectDecisionOrder(member, decisionChangeHeading(before + 1));
    await expect(panel(member)).toContainText(`“${withdrawnTitle}” was withdrawn`);
    await expect(panel(member).getByRole("alert")).toContainText("This preview is no longer valid: the topic context changed");
    // The member's check is from before the withdrawal: `Re-check now` opens the check on the understanding area, its first answer focused.
    await recheckNow(member);
    await expect(understanding(member)).toContainText(`“${withdrawnTitle}” was withdrawn`);
    await expect(understanding(member)).not.toContainText(`“${withdrawnTitle}” changed from`);
    await goToArea(member, "evidence");
    await expect(member.locator(`#${recordAnchor("claim", dependent)}`)).toContainText("Evidence withdrawn/unavailable — 1 cited evidence item(s). Review needed.");
    await expect(member.locator(`#${recordAnchor("claim", independent)}`)).not.toContainText("Review needed");
    await expect(member.locator(`#${recordAnchor("claim", lostClaim)}`)).not.toContainText("Review needed");

    const lossRecord = member.locator(`#${recordAnchor("material", lost)}`);
    const lossForm = await form(lossRecord, "Report original location unavailable");
    await lossForm.getByLabel("Reason", { exact: true }).fill("The publisher removed the original location");
    await lossForm.getByRole("button", { name: "Report original location unavailable", exact: true }).click();
    await expect(lossRecord).toContainText(`Original location unavailable (reported by ${handles[1]} on`);
    await expect(lossRecord).toContainText("The publisher removed the original location");
    // A different named state from the withdrawal (whose record names it).
    await expect(materialState(lossRecord)).toContainText("Original location unavailable");
    await expect(materialState(lossRecord)).not.toContainText("Withdrawn");
    await expect(member.locator(`#${recordAnchor("claim", lostClaim)}`)).toContainText("Evidence withdrawn/unavailable");
    await goToArea(member, "decision");
    await expect(panel(member)).toContainText(`“${lostTitle}” has an unavailable original location`);
    await expect(panel(member)).not.toContainText(`${lostTitle} v0 → v1`);
    await expectTopicVersion(panel(member), before + 2);

    const privateBefore = before + 2;
    await goToArea(owner, "decision");
    await expectTopicVersion(panel(owner), privateBefore);
    workbench(directory, topic, handles[0], { WithdrawMaterial: { material_id: privateMaterial, reason: "Private source withdrawn" } });
    await goToArea(owner, "evidence");
    await expect(owner.locator(`#${recordAnchor("material", privateMaterial)}`)).toContainText("Private source withdrawn");
    await expect(owner.locator(`#${recordAnchor("claim", privateClaim)}`)).toContainText("Evidence withdrawn/unavailable");
    await goToArea(owner, "decision");
    expect(await shownTopicVersion(panel(owner))).toBe(privateBefore);
    await goToArea(owner, "evidence");
    await goToArea(member, "evidence");
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`)).not.toContainText("Evidence withdrawn/unavailable");
    await expect(member.locator(`#${recordAnchor("claim", privateClaim)}`).getByText(limit, { exact: true })).toBeVisible();

    for (const [id, title] of [[withdrawn, withdrawnTitle], [lost, lostTitle]]) {
      const claimForm = await form(workbenchRoot(owner), "Record claim");
      await expect(claimForm.getByRole("checkbox", { name: `${title} v1`, exact: true })).toHaveCount(0);
      await refuseWorkbench(owner, directory, topic, { RecordClaim: { body: "Invalid new citation", form: "Claim", state: "Uncertainty", evidence: [{ material_id: id, version: 1 }], condition: null, scope: null, review_result: null } });
      await refuseWorkbench(owner, directory, topic, { ReviewClaim: { claim_id: dependent, version: 1, condition: null, state: "Uncertainty", evidence: [{ material_id: id, version: 1 }], result: "Invalid new review citation" } });
    }
    await openSession(owner, "always");
    await owner.getByRole("textbox", { name: "Question", exact: true }).fill("What can still be independently reviewed?");
    await owner.getByRole("button", { name: "Ask privately", exact: true }).click();
    await expect(owner.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
    const composer = await form(owner, "Generate summary");
    await composer.getByRole("checkbox", { name: "Include Q&A 1", exact: true }).check();
    for (const [id, title] of [[withdrawn, withdrawnTitle], [lost, lostTitle]]) {
      await expect(composer.getByRole("checkbox", { name: `Attach material: ${title}`, exact: true })).toHaveCount(0);
      // A forged stale selection still reaches the server's exclusion judgment.
      let forged: unknown;
      await owner.route("**/*generate_sharing_summary*", async route => {
        forged = { ...route.request().postDataJSON(), material_ids: [id], command_id: randomUUID() };
        await route.continue({ postData: JSON.stringify(forged) });
      }, { times: 1 });
      const [response] = await Promise.all([
        owner.waitForResponse(response => response.url().includes("generate_sharing_summary") && response.request().method() === "POST"),
        composer.getByRole("button", { name: "Generate summary", exact: true }).click(),
      ]);
      // A refusal is the stream's outcome (a 200). The server's refusal stays on the form, with its inputs.
      expect(response.ok()).toBe(true);
      await expect(composer.getByRole("alert")).toHaveText("Not committed: request denied. Your inputs are retained.");
      // The forged body, sent again directly (a refusal records nothing), is refused before any stage.
      expect(await jobDirectly(owner, response.request(), forged)).toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "Denied" } }]);
      await expect(composer.getByRole("checkbox", { name: "Include Q&A 1", exact: true })).toBeChecked();
      await expect(owner.getByRole("heading", { name: "AI summary 1", exact: true })).toHaveCount(0);
    }
    await openDecision(member, other, readyDecisionHydrated);
    expect(await shownTopicVersion(panel(member))).toBe(otherVersion);
    await goToArea(member, "understanding");
    await expect(understanding(member).getByRole("article").getByText(otherCheck, { exact: true })).toBeVisible();
    await expect(understanding(member)).not.toContainText("No longer current");
    await onEveryArea(member, () => expect(member.locator("body")).not.toContainText("Evidence withdrawn/unavailable"));
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function commandFile(directory: string, topic_id: string, action: unknown): string {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id, action }));
  return path;
}
async function refuseWorkbench(page: Page, directory: string, topic: string, action: unknown) {
  const claims = page.getByRole("region", { name: "Claims", exact: true }).locator("ul.claim-list > li.claim-record");
  const before = await claims.allTextContents();
  const result = spawnSync(cli!, ["admin", "workbench", "--as", handles[0], "--command", commandFile(directory, topic, action)], { encoding: "utf8", env: process.env });
  expect(result.error).toBeUndefined();
  expect(result.status).not.toBeNull();
  expect(result.status).not.toBe(0);
  expect(result.stderr).toContain("ideapot-cli: workbench request failed");
  // The CLI deliberately hides application errors. A fresh server-backed
  // page must retain every claim, citation and review-history entry instead.
  await page.reload();
  await ready(page);
  await expect(claims).toHaveCount(before.length);
  expect(await claims.allTextContents()).toEqual(before);
}
/** Runs `check` on each of the topic's four screens in turn; ends on the decision area. */
async function onEveryArea(page: Page, check: () => Promise<void>) {
  for (const area of areas) {
    await goToArea(page, area);
    await check();
  }
}
async function addQuestion(page: Page, question: string) {
  const target = await form(understanding(page), "Add key question");
  await target.getByLabel("Key question", { exact: true }).fill(question);
  await submitForm(page, target, "Add key question", topicCommit("understanding"));
}
async function align(page: Page, question: string) {
  const target = await form(understanding(page), "Check understanding");
  await answerQuestion(target, question, "Only evidence that remains available can be independently reviewed");
  await fillCheckReason(target, "Reviewed the present topic context");
  await submitForm(page, target, "Check understanding", topicCommit("understanding"));
}
async function agree(page: Page) {
  const target = await form(panel(page), "Your statement");
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption("Agree");
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption("Holder");
  await target.getByLabel("Reason", { exact: true }).fill("Reviewed this context");
  await submitForm(page, target, "Submit statement", topicCommit("agreement"));
}
