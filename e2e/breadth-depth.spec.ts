import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Request } from "@playwright/test";
import { askButton, askSession, breadthDepthChecks, checkForm, checkHeading, checkOpener as opener, events, jobDirectly, jobSession, kinds, missingMemberPerspectives, noLeaks, noUnderstanding, openEvidence, openPrivatePanel, openPrivateTools, openSession, privatePanel, probe, questionInput, ready, readyOverview, recordAnchor, registerMaterial, remaining, responseText, routes, run, sessionStatus, signIn } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer", "tracer_consultant"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
const questionLimit = Number(process.env.IDEAPOT_QUESTION_LIMIT ?? "10");
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
if (!Number.isSafeInteger(questionLimit) || questionLimit < 3) throw new Error("Breadth and depth scenarios require IDEAPOT_QUESTION_LIMIT >= 3");

type CheckArea = { label: string; importance: "normal" | "high"; requested: boolean; level?: "covered" | "shallow" | "missing"; note?: string };
type Check = {
  check_id: string;
  areas: CheckArea[];
  answer: { evidence: string[] };
  missing_members: { handle: string }[];
  members_changed: boolean;
  records_used: { perspective_records: number; materials: number; related_reasons: number };
};
type Session = { session_id: string; remaining: number; turns: { turn_id: string; question: string }[]; breadth_depth_checks?: Check[] };
type CheckPayload = { request: { session_id: string; command_id: string; areas: { label: string; importance: string }[] } };

const requestKeys = ["areas", "command_id", "session_id"];
const checkKeys = ["answer", "areas", "check_id", "members_changed", "missing_members", "proposals", "records_used"];
const privateLine = "Private to you. Not shared, and not anyone's understanding check.";
const limitation = "This check uses only records you can access. It is not a complete analysis.";
const changedLine = "Related members changed since this check. Run a new check for a current view.";
const everyoneLine = "Every related member's perspective appears in the records you can access.";
const defaultImportance = "Importance: Normal (default — the AI does not rate importance)";
const result = (page: Page, number: number) => breadthDepthChecks(page).filter({ has: page.getByRole("heading", { name: `Breadth and depth check ${number}`, exact: true }) });

test("a private breadth and depth check shows requested and missing areas and missing related-member perspectives without creating alignment", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner, observer, consultant] = fixture.pages;
    await probe(observer);
    await expect.poll(async () => (await events(observer)).length).toBe(1);
    const observerTitle = `Observer evidence ${fixture.unique}`;
    const hiddenTitle = `Hidden consultant note ${fixture.unique}`;
    // The observer contributes to a record the owner can read; the consultant's only record is private to the consultant.
    register(fixture.directory, fixture.topic, handles[1], observerTitle, "Topic members");
    register(fixture.directory, fixture.topic, handles[2], hiddenTitle, "Only me");
    await expect(owner.getByRole("heading", { name: observerTitle, exact: true })).toBeVisible();

    await openSession(owner);
    const first = await ask(owner, `Private pilot question ${fixture.unique}`);
    const articles = await privatePanel(owner).getByRole("article").count();
    // Each Q&A has its own share (the panel has no selection boxes).
    const selections = await privatePanel(owner).getByRole("button", { name: /^Share Q&A \d+$/ }).count();
    expect(articles).toBe(1);
    expect(selections).toBe(1);
    const left = first.remaining;

    // The form is not in the DOM until the opener is used, and an unnamed area is refused in the browser.
    await expect(checkForm(owner)).toHaveCount(0);
    await expect(privatePanel(owner).getByRole("alert")).toHaveCount(0);
    await openPrivateTools(owner);
    await opener(owner).click();
    const form = checkForm(owner);
    await expect(form.getByText("The AI checks which areas the records you can access cover, how deeply, and what is missing. Only you see the result, and it uses one question from this session.", { exact: true })).toBeVisible();
    await expect(form.getByText("Areas you do not mark count as Normal. The AI does not rate importance.", { exact: true })).toBeVisible();
    await form.getByRole("button", { name: "Add area", exact: true }).click();
    const writes = observeChecks(owner);
    await form.getByRole("button", { name: "Run check", exact: true }).click();
    await expect(form.getByRole("alert")).toHaveText("Not submitted: 1 field needs attention.");
    const unnamed = form.getByLabel("Area 1", { exact: true });
    await expect(unnamed).toHaveAttribute("aria-invalid", "true");
    await expect(unnamed).toHaveAccessibleDescription("Name area 1 or remove it.");
    await expect(unnamed).toBeFocused();
    expect(writes.requests).toEqual([]);
    writes.stop();

    const pilot = `Pilot evidence ${fixture.unique}`;
    const rollout = `Rollout timeline ${fixture.unique}`;
    await form.getByLabel("Area 1", { exact: true }).fill(pilot);
    const importance = form.getByRole("group", { name: "Importance of area 1", exact: true });
    await expect(importance.getByRole("radio", { name: "Normal", exact: true })).toBeChecked();
    await importance.getByRole("radio", { name: "High", exact: true }).check();
    await form.getByRole("button", { name: "Add area", exact: true }).click();
    await form.getByLabel("Area 2", { exact: true }).fill(rollout);
    await expect(form.getByRole("group", { name: "Importance of area 2", exact: true }).getByRole("radio", { name: "Normal", exact: true })).toBeChecked();

    const { payload, response: checked, request } = await runCheck(owner);
    expect(Object.keys(payload.request).sort()).toEqual(requestKeys);
    expect(payload.request.session_id).toBe(first.session_id);
    expect(payload.request.areas).toEqual([{ label: pilot, importance: "high" }, { label: rollout, importance: "normal" }]);
    expect(checked.breadth_depth_checks).toHaveLength(1);
    expect(checked.turns).toHaveLength(1);
    const check = checked.breadth_depth_checks![0];
    expect(Object.keys(check).sort()).toEqual(checkKeys);
    expect(check.missing_members).toEqual([{ handle: handles[2] }]);
    expect(check.records_used).toEqual({ perspective_records: 0, materials: 1, related_reasons: 2 });
    expect(check.members_changed).toBe(false);
    expect(check.areas).toEqual([
      { label: pilot, importance: "high", requested: true, level: "missing", note: "Synthetic depth note for requested area 1" },
      { label: rollout, importance: "normal", requested: true, level: "shallow", note: "Synthetic depth note for requested area 2" },
      { label: "Operating cost", importance: "normal", requested: false, level: "missing", note: "No accessible record covers operating cost." },
      { label: "Accessibility", importance: "normal", requested: false, level: "missing", note: "No accessible record covers accessibility." },
    ]);
    expect(JSON.stringify(checked)).not.toContain(hiddenTitle);

    // The result appears without a reload, in the contract's order, and focus moves to it.
    const section = result(owner, 1);
    await expect(section).toHaveCount(1);
    await expect(checkHeading(owner, 1)).toBeFocused();
    await expect(checkHeading(owner, 1)).toHaveAttribute("id", recordAnchor("breadth-depth-check", check.check_id));
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 1}`);
    await expect(form).toHaveCount(0);
    const rows = section.locator("li[data-coverage]");
    await expect(rows).toHaveCount(4);
    await expect(rows.nth(0)).toContainText(pilot);
    await expect(rows.nth(0)).toHaveAttribute("data-coverage", "missing");
    for (const text of ["Coverage: Missing from the records you can access", "Importance: High", "Source: Your area", "AI note: Synthetic depth note for requested area 1"]) await expect(rows.nth(0)).toContainText(text);
    await expect(rows.nth(1)).toContainText(rollout);
    await expect(rows.nth(1)).toHaveAttribute("data-coverage", "shallow");
    for (const text of ["Coverage: Covered only briefly", "Importance: Normal", "Source: Your area", "AI note: Synthetic depth note for requested area 2"]) await expect(rows.nth(1)).toContainText(text);
    for (const [index, name] of ["Operating cost", "Accessibility"].entries()) {
      await expect(rows.nth(2 + index)).toContainText(name);
      await expect(rows.nth(2 + index)).toHaveAttribute("data-coverage", "missing");
      for (const text of [defaultImportance, "Source: Designated by the AI"]) await expect(rows.nth(2 + index)).toContainText(text);
    }
    const block = missingMemberPerspectives(section);
    await expect(block.getByText("Related members whose perspective is not in the records you can access: 1.", { exact: true })).toBeVisible();
    const link = block.getByRole("link", { name: `View ${handles[2]}'s participation reason`, exact: true });
    // The reason is on the overview, so the link from the evidence and claims area names the overview's address.
    await expect(link).toHaveAttribute("href", `${routes.topic(fixture.topic)}#related-member-${handles[2]}`);
    await expect(block.getByRole("link")).toHaveCount(1);
    await expect(section.getByRole("link", { name: `View ${handles[1]}'s participation reason`, exact: true })).toHaveCount(0);
    await expect(block.getByText(limitation, { exact: true })).toBeVisible();
    await expect(block.getByText(changedLine, { exact: true })).toHaveCount(0);
    const records = "Records used — perspective records: 0, materials: 1, related-member reasons: 2.";
    await expect(section.getByText(records, { exact: true })).toBeVisible();
    const text = await section.innerText();
    const order = [
      "Breadth and depth check 1", privateLine, "Generated content (not verified)", pilot, rollout, "Operating cost", "Accessibility",
      "Missing areas: 3 (1 marked High by you).", "Some related members' perspectives are missing.",
      "Related members whose perspective is not in the records you can access: 1.", `View ${handles[2]}'s participation reason`, limitation, records,
    ].map(part => { const at = text.indexOf(part); expect(at, part).toBeGreaterThanOrEqual(0); return at; });
    expect(order).toEqual([...order].sort((a, b) => a - b));

    // The link opens the related member's S-02 participation reason.
    await link.click();
    await expect(owner.locator(`#related-member-${handles[2]}`)).toHaveText(`${handles[2]}: Reviews pilot costs ${fixture.unique}`);
    await expect(owner.locator(`#related-member-${handles[2]}`)).toBeVisible();

    // Nothing else changed: no leaked private record, same Q&A list and sharing choices, no understanding or stance.
    expect(await owner.content()).not.toContain(hiddenTitle);
    await openPrivatePanel(owner);
    await expect(privatePanel(owner).getByRole("article")).toHaveCount(articles);
    await expect(privatePanel(owner).getByRole("button", { name: /^Share Q&A \d+$/ })).toHaveCount(selections);
    await noUnderstanding(owner);
    await owner.reload(); await readyOverview(owner);
    await openPrivatePanel(owner);
    await expect(result(owner, 1)).toHaveCount(1);
    await expect(result(owner, 1).getByText(records, { exact: true })).toBeVisible();
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 1}`);

    // Fence: a later public material notification proves the check was already judged for the other members.
    const fenceTitle = `Fence material ${fixture.unique}`;
    register(fixture.directory, fixture.topic, handles[0], fenceTitle, "Topic members");
    await expect.poll(async () => (await events(observer)).some(entry => entry.notification.kind === "material" && entry.notification.topic_id === fixture.topic)).toBe(true);
    expect(await kinds(observer)).not.toContain("ai_session");
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
    const secrets = [pilot, rollout, "Operating cost", "No accessible record covers", "Synthetic depth note", "Breadth and depth check 1", "Check breadth and depth"];
    await noLeaks(observer, secrets);
    // The body is taken as it arrives: a read of the page the reload leaves has lost its body to the reload and is not taken.
    const observerLoad = responseText(observer, candidate => candidate.url().includes("load_topic_ai_reflected") && candidate.ok());
    await observer.reload(); await ready(observer);
    const observerBody = (await observerLoad).text;
    expect(observerBody).toContain(fixture.topic);
    for (const secret of [...secrets, "breadth_depth_checks"]) expect(observerBody).not.toContain(secret);
    await noLeaks(observer, secrets);

    // Someone else's call with the owner's session id is refused exactly like an unknown session, before any stage, and writes nothing.
    const foreign = await jobDirectly(observer, request, { request: { session_id: first.session_id, command_id: randomUUID(), areas: [] } });
    const unknown = await jobDirectly(observer, request, { request: { session_id: randomUUID(), command_id: randomUUID(), areas: [] } });
    expect(foreign).toEqual([{ frame: "Completed", schema_version: 1, outcome: { Refused: "NotFound" } }]);
    expect(foreign).toEqual(unknown);
    for (const secret of [...secrets, first.session_id]) expect(JSON.stringify(foreign)).not.toContain(secret);
    await owner.reload(); await readyOverview(owner);
    await openPrivatePanel(owner);
    await expect(breadthDepthChecks(owner)).toHaveCount(1);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${left - 1}`);
    await expect(consultant.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible();
  } finally { await fixture.close(); }
});

test("related members who changed are shown without a reload and a new check reflects the current members", async ({ browser }) => {
  test.setTimeout(180_000);
  const fixture = await setup(browser);
  try {
    const [owner] = fixture.pages;
    register(fixture.directory, fixture.topic, handles[1], `Observer evidence ${fixture.unique}`, "Topic members");
    await openSession(owner);
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit}`);
    await openPrivateTools(owner);
    await opener(owner).click();
    const first = await runCheck(owner);
    expect(first.payload.request.areas).toEqual([]);
    const original = first.response.breadth_depth_checks![0];
    expect(original.missing_members).toEqual([{ handle: handles[2] }]);
    expect(original.records_used.related_reasons).toBe(2);
    const one = result(owner, 1);
    await expect(one).toHaveCount(1);
    await expect(missingMemberPerspectives(one).getByRole("link", { name: `View ${handles[2]}'s participation reason`, exact: true })).toBeVisible();
    await expect(one.getByText(changedLine, { exact: true })).toHaveCount(0);

    fixture.removeConsultant();
    // The earlier result is re-judged against the current members without a reload.
    await expect(one.getByText(changedLine, { exact: true })).toBeVisible();
    await expect(one.getByRole("link")).toHaveCount(0);
    await expect(one.getByText(everyoneLine, { exact: true })).toBeVisible();
    await expect(one.getByText("Some related members' perspectives are missing.")).toHaveCount(0);
    await expect(one.getByText(/^Related members whose perspective is not in the records/)).toHaveCount(0);

    await openPrivateTools(owner);
    await opener(owner).click();
    const second = await runCheck(owner);
    expect(second.payload.request.areas).toEqual([]);
    const current = second.response.breadth_depth_checks![1];
    expect(current.records_used.related_reasons).toBe(1);
    expect(current.missing_members).toEqual([]);
    expect(current.members_changed).toBe(false);
    const two = result(owner, 2);
    await expect(two).toHaveCount(1);
    await expect(two.getByText(changedLine, { exact: true })).toHaveCount(0);
    await expect(two.getByText(everyoneLine, { exact: true })).toBeVisible();
    await expect(one.getByText(changedLine, { exact: true })).toBeVisible();
    await expect(remaining(owner)).toHaveText(`Remaining questions: ${questionLimit - 2}`);
    await noUnderstanding(owner);
  } finally { await fixture.close(); }
});

test("a check spends one question, the last one pauses the session and the result stays", async ({ browser }) => {
  test.setTimeout(240_000);
  const fixture = await setup(browser);
  try {
    const [owner] = fixture.pages;
    register(fixture.directory, fixture.topic, handles[1], `Observer evidence ${fixture.unique}`, "Topic members");
    await openSession(owner);
    let session: Session | undefined;
    for (let index = 0; index < questionLimit - 1; index++) session = await ask(owner, `Question ${index + 1} ${fixture.unique}`);
    expect(session!.remaining).toBe(1);
    await expect(remaining(owner)).toHaveText("Remaining questions: 1");
    await openPrivateTools(owner);
    await expect(opener(owner)).toBeEnabled();
    await opener(owner).click();
    await runCheck(owner);
    await expect(remaining(owner)).toHaveText("Remaining questions: 0");
    await expect(result(owner, 1)).toHaveCount(1);
    await expect(opener(owner)).toBeDisabled();
    await expect(sessionStatus(owner, "Question budget exhausted. Unresolved questions remain.")).toBeVisible();
    await expect(askButton(owner)).toBeDisabled();
    await owner.reload(); await ready(owner);
    await openPrivatePanel(owner);
    await expect(result(owner, 1)).toHaveCount(1);
    await expect(checkHeading(owner, 1)).toBeVisible();
    // The way to make another check waits among the private tools, still held by the spent budget.
    await openPrivateTools(owner);
    await expect(opener(owner)).toBeDisabled();
  } finally { await fixture.close(); }
});

async function setup(browser: Browser) {
  const directory = mkdtempSync(join(tmpdir(), "ideapot-breadth-depth-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const title = `Breadth and depth ${unique}`;
    const related = [
      { handle: handles[1], reason: `Reviews pilot evidence ${unique}` },
      { handle: handles[2], reason: `Reviews pilot costs ${unique}` },
    ];
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts.push({ handle: handles[2], password_env: "TRACER_CONSULTANT_PASSWORD" });
    fixture.topics = [
      { key: `breadth-depth-${unique}`, owner: handles[0], title, purpose: "See which areas the records cover and whose perspective is missing", members: handles.slice(1), related },
    ];
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const path = join(directory, "fixture.json");
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === `breadth-depth-${unique}`)?.topic_id;
    if (!topic) throw new Error("Seed CLI omitted the breadth and depth topic");
    const accountId = (handle: string): string => {
      const id = seeded.people.find((entry: { handle: string }) => entry.handle === handle)?.account_id;
      if (!id) throw new Error(`Seed CLI omitted ${handle}`);
      return id;
    };
    const ownerId = accountId(handles[0]);
    const pages = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of pages.entries()) {
      await signIn(page, handles[index], passwords[index]!);
      await openEvidence(page, topic);
    }
    return {
      directory, unique, topic, ownerId, pages,
      removeConsultant: () => run(["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", handles[2]]),
      close: async () => { await Promise.all(contexts.map(context => context.close())); rmSync(directory, { recursive: true, force: true }); },
    };
  } catch (error) {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
    throw error;
  }
}

function register(directory: string, topic: string, handle: string, title: string, audience: "Topic members" | "Only me") {
  return registerMaterial(directory, topic, handle, { filename: "evidence.md", title, body: `# ${title}\nSECRET BODY ${title}`, audience });
}

async function ask(page: Page, question: string): Promise<Session> {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const session = await askSession<Session>(page, response);
  await expect(questionInput(page)).toHaveValue("");
  await expect(privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) })).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return session;
}

/** Submits the open form and returns the browser's request body, the session once the check has landed (the form closes) and the request. */
async function runCheck(page: Page): Promise<{ payload: CheckPayload; response: Session; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("check_topic_breadth_depth")),
    checkForm(page).getByRole("button", { name: "Run check", exact: true }).click(),
  ]);
  const session = await jobSession<Session>(page, response, () => expect(checkForm(page)).toHaveCount(0));
  return { payload: response.request().postDataJSON() as CheckPayload, response: session, request: response.request() };
}

/** Counts check submissions made while the form refuses them. */
function observeChecks(page: Page) {
  const requests: string[] = [];
  const listener = (request: Request) => {
    if (request.method() === "POST" && request.url().includes("check_topic_breadth_depth")) requests.push(request.url());
  };
  page.on("request", listener);
  return { requests, stop: () => page.off("request", listener) };
}
