import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import { answerMarker, askButton, commit, decisionPanel, earlierAnswer, facilitationMode as mode, findReuseCandidates, form, goToArea, hydrated, keyQuestions, openEvidence, openPrivatePanel, openSession, openUnderstanding, perspectiveReason, privatePanel, questionInput, readAgainButton, readyUnderstanding, remaining, reuseCandidates as candidates, shareQaWith, signIn, understanding } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 2) throw new Error("Answer reuse scenarios require IDEAPOT_QUESTION_LIMIT >= 2");

type AskRequest = { command_id: string; question: string; facilitation_mode?: string };
type Answer = { evidence: string[]; hypotheses: string[]; unknowns: string[] };
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string; answer: Answer; facilitation_mode?: string }[] };
type Candidate = { session_id: string; turn_id: string; source: "own" | "shared"; author: string; question: string; facilitation_mode?: string; answer: Answer; changed_context: ("claim" | "invariant" | "material")[] };
const turn = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
const unavailable = "This answer is no longer available";

// The seed CLI rejects unknown fields and cannot import sessions/turns. Real asks
// always record EvidenceUsed provenance, so missing-lineage legacy exclusion is
// covered by application tests rather than fabricating a legacy browser response.

test("own normalized answers are optional, Use preserves budget, and only an actual re-ask debits", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser, 1);
  try {
    const [page] = fixture.pages;
    await openTopicSession(page, fixture.topic);
    await mode(page).selectOption("clarification");
    const question = `Review the recorded evidence ${randomUUID()}`;
    const first = await ask(page, question);
    const repeated = `  ${question.toUpperCase().replaceAll(" ", "   ")}？！  `;
    const marker = answerMarker(first.session);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);

    // The mode is part of equivalence; a plain question cannot reuse clarification.
    expect(await find(page, repeated)).toEqual([]);
    await expect(candidates(page)).toHaveCount(0);
    // Changing mode triggers the same debounced read as editing the question.
    const listed = page.waitForResponse(response => response.ok() && response.url().includes("find_reuse_candidates"));
    await mode(page).selectOption("clarification");
    const own = await (await listed).json() as Candidate[];
    expect(own).toHaveLength(1);
    expect(own[0]).toMatchObject({ source: "own", author: "You", session_id: first.session.session_id, turn_id: first.session.turns[0].turn_id, question, facilitation_mode: "clarification" });
    const item = candidates(page).getByRole("list").getByRole("listitem");
    await expect(item).toHaveCount(1);
    await expect(item.getByText(`Question: ${question}`, { exact: true })).toBeVisible();
    await expect(item).toContainText("You");
    await expect(item).toContainText("Facilitation mode: Clarification");
    await expect(askButton(page)).toBeEnabled();
    // Candidate text must not collide with existing global turn locators.
    await expect(page.getByText(question, { exact: true })).toHaveCount(1);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);

    const writes = observeWrites(page);
    // A transport failure must leave the same candidate available for retry.
    await page.route("**/*read_reuse_candidate*", route => route.abort("failed"), { times: 1 });
    const failedRead = page.waitForEvent("requestfailed", request => request.url().includes("read_reuse_candidate"));
    await item.getByRole("button", { name: "Use this answer", exact: true }).click();
    await failedRead;
    await expect(privatePanel(page).getByRole("status").filter({ hasText: "Earlier answers could not be loaded. Please try again." })).toBeVisible();
    await expect(item.getByRole("button", { name: "Use this answer", exact: true })).toBeVisible();
    await expect(earlierAnswer(page, "You")).toHaveCount(0);
    await expect(questionInput(page)).toHaveValue(repeated);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    expect(writes.requests).toEqual([]);
    const reread = page.waitForResponse(response => response.url().includes("read_reuse_candidate"));
    await item.getByRole("button", { name: "Use this answer", exact: true }).click();
    const used = await reread;
    expect(used.ok()).toBe(true);
    expect(await used.json()).toMatchObject({ source: "own", turn_id: first.session.turns[0].turn_id });
    await expect(earlierAnswer(page, "You").getByText(marker, { exact: true })).toBeVisible();
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    expect(writes.requests).toEqual([]);
    await page.reload(); await readyUnderstanding(page);
    await openPrivatePanel(page);
    await expect(askButton(page)).toBeEnabled();
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);

    await mode(page).selectOption("clarification");
    expect(await find(page, repeated)).toHaveLength(1);
    await candidates(page).getByRole("button", { name: "Ask again", exact: true }).click();
    await expect(candidates(page)).toHaveCount(0);
    await expect(questionInput(page)).toHaveValue(repeated);
    await expect(mode(page)).toHaveValue("clarification");
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(1);
    expect(writes.requests).toEqual([]);

    const second = await ask(page, repeated);
    expect(second.request.command_id).not.toBe(first.request.command_id);
    expect(second.request.facilitation_mode).toBe("clarification");
    expect(second.session.turns).toHaveLength(2);
    expect(second.session.remaining).toBe(questionLimit - 2);
    expect(writes.requests).toHaveLength(1);
    writes.stop();
    await page.reload(); await readyUnderstanding(page);
    await openPrivatePanel(page);
    await expect(remaining(page)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await expect(privatePanel(page).getByRole("article")).toHaveCount(2);

    // An identical question in another topic must not disclose the prior answer.
    await openTopicSession(page, fixture.other);
    await mode(page).selectOption("clarification");
    expect(await find(page, repeated)).toEqual([]);
    await expect(candidates(page)).toHaveCount(0);
    await expect(privatePanel(page)).not.toContainText(marker);
  } finally { await fixture.close(); }
});

test("shared candidates show attribution and visible-change reasons without becoming the recipient's understanding", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser, 3);
  try {
    const [owner, member, third] = fixture.pages;
    // The owner records a claim, so the owner works on the evidence and claims area.
    await openTopicSession(owner, fixture.topic, openEvidence);
    await mode(owner).selectOption("clarification");
    const question = `Which evidence should we review ${randomUUID()}?`;
    const original = await ask(owner, question);
    const marker = answerMarker(original.session);
    await shareTurn(owner);
    // Adding a visible claim is a reason to ask again, not a revision of cited input.
    const record = await form(owner, "Record claim");
    const claimBody = `Additional visible context ${randomUUID()}`;
    await record.getByLabel("Claim body", { exact: true }).fill(claimBody);
    await record.getByLabel("Contribution form").selectOption({ label: "Claim" });
    await record.getByLabel("Verification state").selectOption({ label: "Uncertainty" });
    const committed = await commit(owner, record, "Record claim");
    await expect(owner.locator(`#claim-${committed.target_id}`)).toContainText(claimBody);

    await openTopicSession(member, fixture.topic);
    await mode(member).selectOption("clarification");
    const visible = await find(member, question);
    expect(visible).toHaveLength(1);
    expect(visible[0]).toMatchObject({ source: "shared", author: handles[0], session_id: original.session.session_id, turn_id: original.session.turns[0].turn_id, changed_context: ["claim"] });
    const item = candidates(member).getByRole("list").getByRole("listitem");
    await expect(item).toHaveCount(1);
    await expect(item).toContainText(handles[0]);
    await expect(item.getByText(perspectiveReason, { exact: true })).toBeVisible();
    await expect(item.getByText("Context changed since this answer: claim", { exact: true })).toBeVisible();
    await expect(item.getByText(`Question: ${question}`, { exact: true })).toBeVisible();
    await expect(askButton(member)).toBeEnabled();
    const writes = observeWrites(member);
    const read = member.waitForResponse(response => response.url().includes("read_reuse_candidate"));
    await item.getByRole("button", { name: "Use this answer", exact: true }).click();
    const response = await read;
    expect(response.ok()).toBe(true);
    expect(await response.json()).toMatchObject({ source: "shared", author: handles[0], turn_id: original.session.turns[0].turn_id });
    await expect(earlierAnswer(member, handles[0]).getByText(marker, { exact: true })).toBeVisible();
    await expect(earlierAnswer(member, handles[0]).getByRole("heading", { name: "Evidence", exact: true })).toBeVisible();
    await expect(remaining(member)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(privatePanel(member).getByRole("article")).toHaveCount(0);
    expect(writes.requests).toEqual([]);
    await member.reload(); await readyUnderstanding(member);
    await openPrivatePanel(member);
    await expect(askButton(member)).toBeEnabled();
    await expect(remaining(member)).toHaveText(`Remaining questions: ${questionLimit}`);
    await expect(privatePanel(member).getByRole("article")).toHaveCount(0);
    await hydrated(understanding(member));
    await expect(readAgainButton(member)).toBeVisible();
    await expect(understanding(member).getByRole("article")).toHaveCount(0);
    await expect(keyQuestions(understanding(member))).toHaveCount(0);
    await expect(member.getByText("Current stance", { exact: true })).toHaveCount(0);
    await goToArea(member, "decision");
    await expect(decisionPanel(member).getByRole("heading", { name: "No decision wording yet", exact: true })).toBeVisible();
    expect(writes.requests).toEqual([]);
    writes.stop();

    await openTopicSession(third, fixture.topic);
    await mode(third).selectOption("clarification");
    expect(await find(third, question)).toEqual([]);
    await expect(candidates(third)).toHaveCount(0);
    await expect(privatePanel(third).getByText(perspectiveReason, { exact: true })).toHaveCount(0);
    // The workbench, the understanding panel and the decision panel stand on their own areas now; none of them shows the answer.
    for (const area of ["understanding", "evidence", "decision"] as const) {
      await goToArea(third, area);
      for (const surface of [await third.content(), await third.locator("body").ariaSnapshot()]) {
        for (const secret of [marker, original.session.session_id, original.session.turns[0].turn_id]) expect(surface).not.toContain(secret);
      }
    }
    await expect(remaining(third)).toHaveText(`Remaining questions: ${questionLimit}`);
  } finally { await fixture.close(); }
});

test("revoking a share after listing forces a fresh Use read with only neutral unavailability", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser, 2);
  try {
    const [owner, member] = fixture.pages;
    await openTopicSession(owner, fixture.topic);
    const question = `Review this shared answer ${randomUUID()}`;
    const original = await ask(owner, question);
    const marker = answerMarker(original.session);
    await shareTurn(owner);
    await openTopicSession(member, fixture.topic);
    expect(await find(member, question)).toHaveLength(1);
    const use = candidates(member).getByRole("button", { name: "Use this answer", exact: true });
    await expect(use).toBeVisible();

    const own = privatePanel(owner).getByRole("region", { name: "Your shares", exact: true });
    const grant = own.getByRole("listitem").filter({ hasText: question }).filter({ hasText: handles[1] });
    await grant.getByRole("button", { name: "Stop sharing", exact: true }).click();
    await expect(own).toContainText("Content already read is not recalled.");
    await own.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
    await expect(owner.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
    await expect(grant).toHaveCount(0);
    // Do not edit the member's question or reload: exercise the already-listed item.
    await expect(use).toBeVisible();
    const writes = observeWrites(member);
    const reread = member.waitForResponse(response => response.url().includes("read_reuse_candidate"));
    await use.click();
    const response = await reread;
    expect(response.ok()).toBe(true);
    expect(await response.json()).toBeNull();
    await expect(privatePanel(member).getByRole("status").filter({ hasText: new RegExp(`^${unavailable}$`) })).toBeVisible();
    await expect(earlierAnswer(member, handles[0])).toHaveCount(0);
    await expect(candidates(member)).toHaveCount(0);
    await expect(privatePanel(member)).not.toContainText(marker);
    await expect(privatePanel(member)).not.toContainText(perspectiveReason);
    await expect(privatePanel(member).getByRole("heading", { name: "Evidence", exact: true })).toHaveCount(0);
    await expect(questionInput(member)).toHaveValue(question);
    await expect(remaining(member)).toHaveText(`Remaining questions: ${questionLimit}`);
    expect(writes.requests).toEqual([]);
    writes.stop();
    await member.reload(); await readyUnderstanding(member);
    await openPrivatePanel(member);
    await expect(askButton(member)).toBeEnabled();
    await expect(remaining(member)).toHaveText(`Remaining questions: ${questionLimit}`);
    expect(await find(member, question)).toEqual([]);
    await expect(candidates(member)).toHaveCount(0);
    await expect(privatePanel(member).getByRole("article")).toHaveCount(0);
  } finally { await fixture.close(); }
});

test("a committed public evidence revision excludes stale own and shared answers", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser, 2);
  try {
    const material = workbench(fixture.directory, fixture.topic, { RegisterMaterial: { filename: "reuse-evidence.md", title: "Reuse evidence", body: "Original evidence for the reuse question", audience: "Topic members", original_location: "https://example.test/reuse-evidence", source_revision: null, authored_at_micros: null } });
    const claim = workbench(fixture.directory, fixture.topic, { RecordClaim: { body: "A short uncertain claim supported by reuse evidence", form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } });
    const [owner, member] = fixture.pages;
    // The owner revises a material, so the owner works on the evidence and claims area.
    await openTopicSession(owner, fixture.topic, openEvidence);
    const question = `Review the cited reuse evidence ${randomUUID()}`;
    await ask(owner, question);
    await shareTurn(owner);
    await openTopicSession(member, fixture.topic);
    expect(await find(member, question)).toHaveLength(1);
    expect(await find(owner, question)).toHaveLength(1);
    await questionInput(owner).fill("");
    const record = owner.locator(`#material-${material}`);
    const revision = await form(record, "Register new version");
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "reuse-evidence.md", mimeType: "text/markdown", buffer: Buffer.from("Revised evidence for the reuse question") });
    await revision.getByLabel("Reason for new version", { exact: true }).fill("Correct the cited reuse evidence");
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    await expect(record).toContainText("Version 2");
    await expect(owner.locator(`#claim-${claim}`)).toContainText("Reuse evidence v1 (now v2)");
    await expect(turn(owner, question)).toContainText("Evidence changed — regenerate before use");
    expect(await find(owner, question)).toEqual([]);
    await expect(candidates(owner)).toHaveCount(0);
    await member.reload(); await readyUnderstanding(member);
    await openPrivatePanel(member);
    await expect(askButton(member)).toBeEnabled();
    expect(await find(member, question)).toEqual([]);
    await expect(candidates(member)).toHaveCount(0);
    // Shared delivery also reflects current viewer-authorized staleness after
    // clearing the stored badge; reuse independently rejects that same answer.
    // Received shares are on the evidence and claims area.
    await goToArea(member, "evidence");
    const received = member.getByRole("region", { name: "Shared with you", exact: true });
    await expect(received.getByText(question, { exact: true })).toBeVisible();
    await expect(received).toContainText("Evidence changed — regenerate before use");
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 1}`);
    await expect(remaining(member)).toHaveText(`Remaining questions: ${questionLimit}`);
  } finally { await fixture.close(); }
});

async function setup(browser: Browser, count: number) {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-answer-reuse-"));
  const contexts = await Promise.all(handles.slice(0, count).map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = ["reuse", "other"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Answer reuse ${key} ${unique}`, purpose: "Choose accessible earlier answers without automatic reuse", members: handles.slice(1), related: [] }));
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = (key: string): string => {
      const id = seeded.topics.find((entry: { key: string }) => entry.key === `${key}-${unique}`)?.topic_id;
      if (!id) throw new Error(`Seed CLI omitted ${key} topic`);
      return id;
    };
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
    }
    return { directory, topic: topic("reuse"), other: topic("other"), pages, close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); } };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

/** Opens `topic` on an area (by default understanding and stance) and its private AI session. */
async function openTopicSession(page: Page, topic: string, open: typeof openUnderstanding = openUnderstanding) {
  await open(page, topic);
  await openSession(page);
}

async function ask(page: Page, question: string): Promise<{ session: Session; request: AskRequest }> {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const payload = response.request().postDataJSON() as { request: AskRequest };
  expect(payload.request.command_id).toMatch(/^[0-9a-f-]{36}$/);
  expect(payload.request.question).toBe(question);
  const session = await response.json() as Session;
  await expect(questionInput(page)).toHaveValue("");
  await expect(turn(page, question)).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return { session, request: payload.request };
}

const find = (page: Page, question: string) => findReuseCandidates<Candidate>(page, question);

const shareTurn = (page: Page) => shareQaWith(page, handles.slice(1), handles[1]);

function observeWrites(page: Page) {
  const requests: string[] = [];
  const listener = (request: Request) => {
    if (request.method() === "POST" && /ask_topic_ai|submit_workbench|submit_understanding|submit_agreement|save_private_insight|generate_sharing_summary|share_selected_items/.test(request.url())) requests.push(request.url());
  };
  page.on("request", listener);
  return { requests, stop: () => page.off("request", listener) };
}

function workbench(directory: string, topic_id: string, action: object): string {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id, action }));
  return JSON.parse(execFileSync(cli!, ["admin", "workbench", "--as", handles[0], "--command", path], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] })).target_id;
}
