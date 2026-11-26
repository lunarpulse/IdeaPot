import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Locator, Page, Request } from "@playwright/test";
import { answeredSession, askSession, commit, decisionPanel, evidenceChoice, form, jobDirectly, openDecision, openEvidence, openPrivatePanel, openPrivateTools, openSession, privatePanel, recordAnchor, recordTail, registerMaterial, remaining, shownTopicVersion, signIn, workbench } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });
const answer = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });
/** The claim every objection here is raised on (`cite`): the selected objection's line names it by its start. */
const claimBody = "A claim requiring review";

for (const resolution of ["Rejected", "Accepted"] as const) {
  test(`${resolution} objection reaches the model only after explicit submission and follow-up stays passive`, async ({ browser }) => {
    test.setTimeout(180_000);
    const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-ai-"));
    const context = await browser.newContext();
    try {
      const { topic, other } = seed(directory);
      const material = register(directory, topic, "Public evidence", "Topic members");
      const claim = cite(directory, topic, material);
      const otherMaterial = register(directory, other, "Unrelated evidence", "Topic members");
      const otherClaim = cite(directory, other, otherMaterial);
      const page = await context.newPage();
      await signIn(page, handles[0], passwords[0]!, { waitHydrated: false }); await openDecision(page, other);
      const otherBefore = await page.locator(`#${recordAnchor("claim", otherClaim)}`).textContent();
      const otherVersion = await shownTopicVersion(decisionPanel(page));
      await openEvidence(page, topic);
      const { objection, id: objectionId } = await raise(page.locator(`#${recordAnchor("claim", claim)}`), "Recorded concern about the inference", material);
      const maintain = await form(objection, "Maintain objection");
      await commit(maintain.page(), maintain, "Maintain objection");
      const requests: Request[] = [];
      page.on("request", request => {
        if (request.method() === "POST" && /ask_topic_ai|open_topic_ai_session/.test(request.url())) requests.push(request);
      });
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      // The line names the objection by its place among its claim's objections (the first) and the claim's start, never by its identifier.
      await expect(page.getByRole("status").filter({ hasText: /^Selected objection/ })).toHaveText(`Selected objection: objection 1 on “${claimBody}”`);
      expect(objectionId).toMatch(/^[0-9a-f-]{36}$/);
      await expect(objection).toHaveAttribute("id", recordAnchor("objection", objectionId));
      for (const surface of [await privatePanel(page).innerHTML(), await privatePanel(page).ariaSnapshot()]) {
        for (const name of [objectionId, recordTail(objectionId)]) expect(surface).not.toContain(name);
      }
      await expect(page.getByRole("textbox", { name: "Question", exact: true })).toBeFocused();
      // No session yet: the panel offers to open one in its private tools.
      await openPrivateTools(page);
      await expect(privatePanel(page).getByRole("button", { name: "Open private session", exact: true })).toBeVisible();
      await expect(page.getByRole("heading", { name: "Private AI response", exact: true })).toHaveCount(0);
      expect(requests).toHaveLength(0);
      await openSession(page, "always");
      await expect(remaining(page)).toBeVisible();
      const budget = Number((await remaining(page).innerText()).match(/\d+/)![0]);
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(0);
      expect(budget).toBeGreaterThan(1);
      await ask(page, "What uncertainty should we investigate?");
      const reviewing = answer(page, "What uncertainty should we investigate?");
      for (const fact of ["[Objection]", "Status: Reviewing", "Recorded concern about the inference", "The person who raised the objection", "No reason recorded"]) await expect(reviewing).toContainText(fact);
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 1}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(1);
      await expect(reviewing.getByRole("heading", { name: "Follow-up question", exact: true })).toBeVisible();
      await expect(reviewing.getByText("어떤 근거를 더 확인하면 좋을까요?", { exact: true })).toBeVisible();
      await reviewing.getByText("어떤 근거를 더 확인하면 좋을까요?", { exact: true }).click();
      await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 1}`);
      expect(requests.filter(request => request.url().includes("ask_topic_ai"))).toHaveLength(1);

      const resolve = await form(objection, "Resolve objection");
      await resolve.getByRole("combobox", { name: "Resolution", exact: true }).selectOption(resolution);
      if (resolution === "Accepted") {
        await resolve.getByRole("combobox", { name: "Verification state", exact: true }).selectOption("Verified fact");
        await resolve.getByLabel("Review result", { exact: true }).fill("Recorded review supports the correction");
        await resolve.getByRole("checkbox", { name: "Public evidence v1", exact: true }).check();
      } else {
        await resolve.getByLabel("Known reason", { exact: true }).fill("Recorded review retains the claim");
      }
      await resolve.getByRole("button", { name: "Resolve objection", exact: true }).click();
      await expect(objection.getByText(`${resolution} · Resolved by ${handles[0]}`, { exact: false })).toBeVisible();
      await objection.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
      await ask(page, "Explain the recorded review, not a new verdict");
      const resolved = answer(page, "Explain the recorded review, not a new verdict");
      await expect(resolved).toContainText(`Status: ${resolution}`);
      if (resolution === "Accepted") {
        await expect(resolved).toContainText("Recorded review supports the correction");
        await expect(resolved).toContainText("Uncertainty");
        await expect(resolved).toContainText("Verified fact");
      } else {
        await expect(resolved).toContainText("Recorded review retains the claim");
        await expect(resolved).not.toContainText("Recorded correction:");
      }
      await expect(remaining(page)).toHaveText(`Remaining questions: ${budget - 2}`);
      // Navigating away must not carry the selected objection into another topic.
      await openDecision(page, other);
      expect(await page.locator(`#${recordAnchor("claim", otherClaim)}`).textContent()).toBe(otherBefore);
      expect(await shownTopicVersion(decisionPanel(page))).toBe(otherVersion);
      await openSession(page, "always");
      await ask(page, "Ordinary question in another topic");
      await expect(answer(page, "Ordinary question in another topic")).not.toContainText("[Objection]");
      await expect(answer(page, "Ordinary question in another topic")).not.toContainText("Recorded concern about the inference");
      await openDecision(page, topic);
      await ask(page, "Ordinary question without a selected objection");
      await expect(answer(page, "Ordinary question without a selected objection")).not.toContainText("[Objection]");
    } finally {
      await context.close(); rmSync(directory, { recursive: true, force: true });
    }
  });
}

test("second viewer receives the objection reason but no hidden citation identity or contents", async ({ browser }) => {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-objection-ai-hidden-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const { topic } = seed(directory);
    const title = `Private citation ${randomUUID()}`;
    const material = register(directory, topic, title, "Only me");
    const claim = cite(directory, topic, material);
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    await signIn(owner, handles[0], passwords[0]!, { waitHydrated: false }); await signIn(member, handles[1], passwords[1]!, { waitHydrated: false });
    await openEvidence(owner, topic);
    const { objection } = await raise(owner.locator(`#${recordAnchor("claim", claim)}`), "Topic-visible objection reason", material);
    const id = await objection.getAttribute("id");
    await openEvidence(member, topic);
    const visible = member.locator(`#${id}`);
    await expect(visible).toContainText("Topic-visible objection reason");
    await visible.getByRole("button", { name: "Ask AI about this objection", exact: true }).click();
    await openSession(member, "always");
    const response = await ask(member, "Help identify the next evidence question");
    const result = answer(member, "Help identify the next evidence question");
    await expect(result).toContainText("Status: Reviewing");
    await expect(result).toContainText("Topic-visible objection reason");
    // The ask response's own session: the same command sent again replays it (no stage, so no second question) and is read whole.
    const replayed = await jobDirectly(member, response.request(), response.request().postDataJSON());
    expect(replayed.filter(frame => frame.frame === "Progress"), JSON.stringify(replayed)).toHaveLength(0);
    for (const surface of [JSON.stringify(answeredSession(replayed)), JSON.stringify(await askSession(member, response)), await result.innerText(), await member.content()]) {
      for (const secret of [material, title, "SECRET ORIGINAL CONTENT"]) expect(surface).not.toContain(secret);
    }
  } finally {
    await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true });
  }
});

function seed(directory: string): { topic: string; other: string } {
  const unique = randomUUID();
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Objection AI ${key} ${unique}`, purpose: "Facilitate without verdicts", members: [handles[1]], related: [] }));
  fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
  const path = join(directory, "fixture.json"); writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", path, "--json"], { encoding: "utf8", env: process.env }));
  const id = (key: string) => seeded.topics.find((entry: { key: string }) => entry.key === `${key}-${unique}`).topic_id;
  return { topic: id("a"), other: id("b") };
}
function register(directory: string, topic: string, title: string, audience: string) {
  return registerMaterial(directory, topic, handles[0], { filename: "memo.md", title, body: "SECRET ORIGINAL CONTENT", audience, original_location: "https://example.test/evidence" }).target_id;
}
function cite(directory: string, topic: string, material_id: string) {
  return workbench(directory, topic, handles[0], { RecordClaim: { body: "A claim requiring review", form: "Claim", state: "Uncertainty", evidence: [{ material_id, version: 1 }], condition: null, scope: null, review_result: null } }).target_id;
}
async function raise(record: Locator, reason: string, material: string) {
  const target = await form(record, "Raise objection");
  await target.getByRole("combobox", { name: "Target cited evidence", exact: true }).selectOption(evidenceChoice(material, 1));
  await target.getByLabel("Reason", { exact: true }).fill(reason); const { target_id } = await commit(target.page(), target, "Raise objection");
  const result = record.locator('[id^="objection-"]').filter({ has: record.page().getByText(reason, { exact: true }) });
  await expect(result).toContainText("Reviewing"); return { objection: result, id: target_id };
}
async function ask(page: Page, question: string) {
  await openPrivatePanel(page);
  await page.getByRole("textbox", { name: "Question", exact: true }).fill(question);
  const response = page.waitForResponse(response => response.url().includes("ask_topic_ai") && response.request().method() === "POST");
  await page.getByRole("button", { name: "Ask privately", exact: true }).click();
  const result = await response; expect(result.ok()).toBe(true);
  await expect(page.getByRole("textbox", { name: "Question", exact: true })).toHaveValue("");
  await expect(answer(page, question)).toBeVisible(); return result;
}
