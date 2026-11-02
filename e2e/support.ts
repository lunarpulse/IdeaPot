import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import type { Locator, Page, Request, Response } from "@playwright/test";

type ProbeNotification = { schema_version: number; kind: string; topic_id: string | null; cursor: string };
declare global {
  interface Window {
    sseProbeEvents: { id: string; event: string; notification: ProbeNotification }[];
    sseProbeAbort?: AbortController;
  }
}

/** A draft pins the topic version its panel shows when typing starts, and each panel refreshes from its own notification. After committing through `source`, wait for `target` to show the same topic version. */
export async function expectTopicVersionOf(target: Locator, source: Locator): Promise<void> {
  const version = (await source.locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+)/)![1];
  await expect(target.locator("[data-reflected-cursor] > p").first()).toContainText(`Topic v${version} ·`);
}

export async function ready(page: Page): Promise<void> {
  await expect(page.locator('[data-component="topic-workbench"][data-hydrated="true"]')).toBeVisible();
}

export async function form(scope: Page | Locator, name: string): Promise<Locator> {
  // A form inside a closed <details> is hidden from role queries; locate its disclosure by summary.
  const page = "goto" in scope ? scope : scope.page();
  const disclosure = scope.locator("details").filter({ has: page.locator(":scope > summary", { hasText: new RegExp(`^${name}$`) }) });
  if (!(await disclosure.evaluate(element => (element as HTMLDetailsElement).open))) await disclosure.locator(":scope > summary").click();
  return disclosure.getByRole("form", { name, exact: true });
}

export async function commit(page: Page, target: Locator, name: string): Promise<{ target_id: string }> {
  // Register both listeners before submitting: the authorized read starts as soon as commit completes.
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes("read_topic_workbench"));
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("submit_workbench")),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  const result = await response.json();
  await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  await ready(page);
  return result;
}

export async function signIn(page: Page, handle: string, password: string) {
  page.setDefaultTimeout(15_000);
  await page.goto("/login");
  await page.getByRole("textbox", { name: "Account handle", exact: true }).fill(handle);
  await page.getByLabel("Password", { exact: true }).fill(password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL("**/");
  await expect(page.locator('main[data-hydrated="true"]')).toBeVisible();
}

export function run(args: string[]): string {
  return execFileSync(process.env.IDEAPOT_CLI!, args, { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] });
}

export async function noLeaks(page: Page, secrets: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot(), await page.title()]) {
    for (const secret of secrets) expect(surface).not.toContain(secret);
  }
}

export async function replay(page: Page, request: Request, body: unknown) {
  return page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: JSON.stringify(input.body) });
    return { ok: response.ok, status: response.status, text: await response.text() };
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body });
}

export async function noUnderstanding(page: Page) {
  const record = page.locator('[data-component="alignment-record"]');
  await expect(record).toHaveAttribute("data-hydrated", "true");
  await expect(record.getByRole("article")).toHaveCount(0);
  await expect(page.getByText(/^Aligned at Topic/)).toHaveCount(0);
  await expect(page.getByText(/^Alignment held at Topic/)).toHaveCount(0);
  await expect(page.getByText("Current stance", { exact: true })).toHaveCount(0);
  await expect(page.getByText("No decision wording yet.", { exact: true })).toBeVisible();
}

/** Runs one workbench command through the CLI as `as` and returns its JSON result. */
export function workbench(directory: string, topic: string, as: string, action: unknown): { target_id: string } {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id: topic, action }));
  return JSON.parse(run(["admin", "workbench", "--as", as, "--command", path]));
}

export function register(directory: string, topic: string, title: string) {
  return workbench(directory, topic, "tracer_owner", { RegisterMaterial: { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
}

export const privatePanel = (page: Page) => page.getByRole("region", { name: "Private AI facilitation", exact: true });
export const askButton = (page: Page) => privatePanel(page).getByRole("button", { name: "Ask privately", exact: true });
export const questionInput = (page: Page) => privatePanel(page).getByRole("textbox", { name: "Question", exact: true });
export const remaining = (page: Page) => privatePanel(page).getByText(/^Remaining questions: \d+$/);

export async function openSession(page: Page) {
  const start = privatePanel(page).getByRole("button", { name: "Open private session", exact: true });
  if (await start.count()) await start.click();
  await expect(askButton(page)).toBeEnabled();
}

export async function ask<S extends { remaining: number }>(page: Page, question: string): Promise<{ session: S }> {
  await expect(askButton(page)).toBeEnabled();
  await questionInput(page).fill(question);
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("ask_topic_ai"));
  await askButton(page).click();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const session = await response.json() as S;
  await expect(questionInput(page)).toHaveValue("");
  await expect(privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) })).toBeVisible();
  await expect(remaining(page)).toHaveText(`Remaining questions: ${session.remaining}`);
  return { session };
}

export async function incomingRead<T>(page: Page, topic: string, accept: (items: T[]) => boolean): Promise<{ items: T[]; text: string }> {
  const response: Response = await page.waitForResponse(async candidate => {
    if (!candidate.url().includes("read_incoming_expert_requests_reflected") || !candidate.ok()) return false;
    if (candidate.request().postDataJSON()?.topic_id !== topic) return false;
    const body = await candidate.json().catch(() => null);
    return body?.status === "ready" && accept(body.value);
  });
  const text = await response.text();
  return { items: JSON.parse(text).value as T[], text };
}

/** Load a reflected read through its reload button and return the snapshot the surface applied: every ready read is remembered by cursor, and the surface's `data-reflected-cursor` picks which one was applied. */
export async function reloadReflected<T>(page: Page, surface: Locator, button: string, endpoint: string): Promise<T> {
  const snapshots = new Map<string, T>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes(endpoint)) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") snapshots.set(dto.cursor, dto.value);
  };
  page.on("response", remember);
  try {
    await surface.getByRole("button", { name: button, exact: true }).click();
    let applied: T | undefined;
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

export async function events(page: Page) { return page.evaluate(() => window.sseProbeEvents); }
export async function kinds(page: Page) { return (await events(page)).map(entry => entry.notification.kind); }

/** An independent notification stream that records every frame; `lastEventId` resumes a stored cursor. */
export async function probe(page: Page, lastEventId?: string) {
  await page.evaluate(async token => {
    window.sseProbeAbort?.abort();
    const controller = new AbortController();
    window.sseProbeAbort = controller;
    window.sseProbeEvents = [];
    const response = await fetch("/api/events", { signal: controller.signal, headers: token ? { "Last-Event-ID": token } : {} });
    if (!response.ok || !response.body) throw new Error("Notification stream unavailable");
    const reader = response.body.getReader();
    void (async () => {
      const decoder = new TextDecoder();
      let pending = "";
      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) return;
          pending += decoder.decode(value, { stream: true });
          let boundary: number;
          while ((boundary = pending.indexOf("\n\n")) >= 0) {
            const frame = pending.slice(0, boundary); pending = pending.slice(boundary + 2);
            const lines = frame.split("\n");
            const data = lines.find(line => line.startsWith("data: "))?.slice(6);
            if (!data || controller.signal.aborted) continue;
            window.sseProbeEvents.push({ id: lines.find(line => line.startsWith("id: "))?.slice(4) ?? "", event: lines.find(line => line.startsWith("event: "))?.slice(7) ?? "", notification: JSON.parse(data) });
          }
        }
      } catch (error) {
        if (!controller.signal.aborted) throw error;
      } finally { reader.releaseLock(); }
    })();
  }, lastEventId);
}

export const commandId = expect.stringMatching(/^[0-9a-f-]{36}$/);

// Answer reuse (4.3): the facilitation mode, earlier-answer candidates and sharing of one Q&A.
export const facilitationMode = (page: Page) => privatePanel(page).getByRole("combobox", { name: "Facilitation mode", exact: true });
export const reuseCandidates = (page: Page) => privatePanel(page).getByRole("region", { name: "Earlier answers you can see", exact: true });
export const earlierAnswer = (page: Page, author: string) => privatePanel(page).getByRole("region", { name: `Earlier answer by ${author} · not your understanding check`, exact: true });
export const perspectiveReason = "Another member's answer — your own question is asked from your perspective";

export function answerMarker(session: { turns: { answer: { evidence: string[] } }[] }): string {
  const marker = session.turns[0].answer.evidence.find(value => /^Synthetic answer marker [0-9a-f]{16}$/.test(value));
  if (!marker) throw new Error("Deterministic model omitted its answer-only marker");
  return marker;
}

export async function findReuseCandidates<C>(page: Page, question: string): Promise<C[]> {
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("find_reuse_candidates"));
  await questionInput(page).fill(question);
  const response = await pending;
  expect(response.ok()).toBe(true);
  const result = await response.json() as C[];
  if (result.length) await expect(reuseCandidates(page).getByRole("listitem")).toHaveCount(result.length);
  else await expect(reuseCandidates(page)).toHaveCount(0);
  return result;
}

/** Shares Q&A 1 with `recipient` only; every other of `members` is offered and unchecked. */
export async function shareQaWith(page: Page, members: readonly string[], recipient: string) {
  await page.getByRole("checkbox", { name: "Select Q&A 1 for sharing", exact: true }).check();
  await page.getByRole("button", { name: "Review sharing", exact: true }).click();
  const preview = page.locator('[data-component="sharing-preview"]');
  await expect(preview.locator('[data-component="permission-panel"]')).toBeVisible();
  for (const handle of members) await preview.getByRole("checkbox", { name: handle, exact: true }).setChecked(handle === recipient);
  await expect(preview.getByRole("checkbox", { checked: true })).toHaveCount(1);
  const share = preview.getByRole("button", { name: "Share", exact: true });
  await expect(share).toBeEnabled();
  await expect(share).toHaveAttribute("aria-disabled", "false");
  const pending = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("share_selected_items"));
  await share.click();
  expect((await pending).ok()).toBe(true);
  await expect(page.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
  await expect(preview).toHaveCount(0);
}

// Expert requests (4.5).
export const notShared = "Not shared: your private AI session, its other questions and answers, and its evidence.";
export const composer = (page: Page) => page.locator('[data-component="expert-request-composer"]');
export const requestPreview = (page: Page) => page.locator('[data-component="expert-request-preview"]');
export const sentList = (page: Page) => page.locator('[data-component="sent-expert-requests"]');
export const sentItem = (page: Page, question: string) => sentList(page).getByRole("listitem").filter({ hasText: question });
export const incoming = (page: Page) => page.locator('[data-component="incoming-expert-requests"]');
export const expertOpener = (page: Page, index: number) => privatePanel(page).getByRole("button", { name: `Ask an expert about Q&A ${index}`, exact: true });

/** Opens the composer for Q&A `index`, chooses `recipient`, and previews the given text. */
export async function composeExpertRequest(page: Page, index: number, recipient: string, question: string, reason: string) {
  const listed = page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("list_expert_candidates"));
  await expertOpener(page, index).click();
  expect((await listed).ok()).toBe(true);
  const expertForm = composer(page).getByRole("form", { name: "Expert request", exact: true });
  await expertForm.getByRole("radio", { name: recipient, exact: true }).check();
  await expertForm.getByRole("textbox", { name: "Question for the expert", exact: true }).fill(question);
  await expertForm.getByRole("textbox", { name: "Reason for asking", exact: true }).fill(reason);
  await expertForm.getByRole("button", { name: "Preview request", exact: true }).click();
  await expect(requestPreview(page).getByText(`Question: ${question}`, { exact: true })).toBeVisible();
  await expect(requestPreview(page).getByText(`Reason: ${reason}`, { exact: true })).toBeVisible();
  await expect(requestPreview(page).getByText(notShared, { exact: true })).toBeVisible();
}

export async function sendExpertRequest<P, R extends { question: string }>(page: Page): Promise<{ payload: P; sent: R }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("request_expert_clarification")),
    requestPreview(page).getByRole("button", { name: "Send request", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  // The server-function body is the browser's own JSON encoding of the create command.
  const body = response.request().postDataJSON() as { request: P };
  const payload = body.request;
  const sent = await response.json() as R;
  await expect(composer(page)).toHaveCount(0);
  await expect(sentItem(page, sent.question)).toHaveCount(1);
  return { payload, sent };
}

// Expert responses (4.6).
type ExpertFindBody = { topic_id: string; question: string; recipient_id?: string | null };
export const expertCandidateKeys = ["answer", "author", "changed_context", "context_topic_version", "question", "request_id", "requester", "source"];
export const incomingItem = (page: Page, question: string) => incoming(page).getByRole("listitem").filter({ hasText: `Question: ${question}` });
export const incomingState = (page: Page, request: { request_id: string }) => incoming(page).locator(`#incoming-expert-state-${request.request_id}`);
export const answerForm = (page: Page) => incoming(page).getByRole("form", { name: "Expert answer", exact: true });
export const answerPreview = (page: Page) => page.locator('[data-component="expert-answer-preview"]');
export const expertReuse = (page: Page) => privatePanel(page).getByRole("region", { name: "Earlier expert answers you can see", exact: true });
export const reusedExpert = (page: Page, author: string) => privatePanel(page).getByRole("region", { name: `Expert answer by ${author} · not your understanding check`, exact: true });

export async function sendExpertAnswer<P, I>(page: Page): Promise<{ payload: P; result: I }> {
  const [response] = await Promise.all([
    page.waitForResponse(response => response.request().method() === "POST" && response.url().includes("answer_expert_request")),
    answerPreview(page).getByRole("button", { name: "Send answer", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  // The server-function body is the browser's own JSON encoding of the answer command.
  const body = response.request().postDataJSON() as { request: P };
  const payload = body.request;
  const result = await response.json() as I;
  await expect(answerPreview(page)).toHaveCount(0);
  return { payload, result };
}

/** The recipient answers `request` through the form and its preview. */
export async function answerExpertRequest(page: Page, request: { request_id: string; topic_id: string; question: string }, answer: string, requester: string) {
  await incomingItem(page, request.question).getByRole("button", { name: "Answer", exact: true }).click();
  await answerForm(page).getByRole("textbox", { name: "Your answer", exact: true }).fill(answer);
  await answerForm(page).getByRole("button", { name: "Preview answer", exact: true }).click();
  await expect(answerPreview(page).getByText(`Answer: ${answer}`, { exact: true })).toBeVisible();
  const { payload, result } = await sendExpertAnswer<{ topic_id: string; request_id: string; command_id: string; answer: string }, { response?: unknown }>(page);
  expect(payload).toEqual({ topic_id: request.topic_id, request_id: request.request_id, command_id: commandId, answer });
  expect(result.response).toMatchObject({ state: "answered", answer, available: true });
  await expect(incomingState(page, request)).toHaveText(`Answered — ${requester} can see your answer.`);
}

/** Runs `action` and returns the expert-answer lookup whose request body `accept`s. */
export async function lookupExpertAnswers<C extends object>(page: Page, accept: (body: ExpertFindBody) => boolean, action: () => Promise<unknown>): Promise<C[]> {
  const pending = page.waitForResponse(response => {
    if (response.request().method() !== "POST" || !response.url().includes("find_expert_answer_candidates")) return false;
    const body = response.request().postDataJSON() as ExpertFindBody | null;
    return body !== null && accept(body);
  });
  await action();
  const response = await pending;
  expect(response.ok()).toBe(true);
  const found = await response.json() as C[];
  for (const candidate of found) expect(Object.keys(candidate).sort()).toEqual(expertCandidateKeys);
  return found;
}

/** Types `question` into the S-03 question box and waits for its expert-answer lookup and list. */
export async function findExpertAnswers<C extends object>(page: Page, question: string): Promise<C[]> {
  const found = await lookupExpertAnswers<C>(page, body => body.question === question && (body.recipient_id ?? null) === null, () => questionInput(page).fill(question));
  if (found.length) await expect(expertReuse(page).getByRole("listitem")).toHaveCount(found.length);
  else await expect(expertReuse(page)).toHaveCount(0);
  return found;
}

// Attention list (4.7).
export const attention = (page: Page) => page.locator('[data-component="attention-list"]');
export const attentionItems = (page: Page) => attention(page).getByRole("list", { name: "Attention items", exact: true }).getByRole("listitem");
export const itemByKey = (page: Page, key: string) => attention(page).locator(`li[data-item-key="${key}"]`);

/** Waits for a settled attention read of `scope` (null = S-01) whose list satisfies `accept`. */
export async function attentionRead<L>(page: Page, scope: string | null, accept: (list: L) => boolean, timeout = 60_000): Promise<{ list: L; text: string; request: Request }> {
  const response: Response = await page.waitForResponse(async candidate => {
    if (!candidate.url().includes("read_attention_reflected") || !candidate.ok()) return false;
    if ((candidate.request().postDataJSON()?.topic_id ?? null) !== scope) return false;
    const body = await candidate.json().catch(() => null);
    return body?.status === "ready" && accept(body.value);
  }, { timeout });
  const text = await response.text();
  return { list: JSON.parse(text).value as L, text, request: response.request() };
}

// Breadth and depth check, private key questions and the S-07 understanding check (4.8, 4.9).
export const understanding = (page: Page) => page.locator('[data-component="alignment-record"]');
export const privateBlock = (page: Page) => understanding(page).locator("#private-key-questions");
// The newest check is the only record outside the collapsed history.
export const latestCheck = (page: Page) => understanding(page).locator("[data-reflected-cursor] > article").filter({ hasText: /^(Aligned at Topic v\d+\.|Alignment held at Topic v\d+:)/ });
export const checkOpener = (page: Page) => privatePanel(page).getByRole("button", { name: "Check breadth and depth", exact: true });
export const checkForm = (page: Page) => privatePanel(page).getByRole("form", { name: "Breadth and depth check", exact: true });
export const checkResult = (page: Page, number: number) => privatePanel(page).locator('section[data-component="breadth-depth-check"]').filter({ has: page.getByRole("heading", { name: `Breadth and depth check ${number}`, exact: true }) });
export const proposalsOf = (page: Page, number: number) => checkResult(page, number).locator('[data-component="key-question-proposals"]');
export const reviewForm = (block: Locator) => block.getByRole("form", { name: "Review proposed key questions", exact: true });
export const understand = (scope: Locator, point: string) => scope.getByRole("radio", { name: `I understand: ${point}`, exact: true });
export const disagree = (scope: Locator, point: string) => scope.getByRole("radio", { name: `I disagree or have an objection: ${point}`, exact: true });

export async function readyUnderstanding(page: Page) {
  await ready(page);
  await expect(understanding(page)).toHaveAttribute("data-hydrated", "true");
  await expect(understanding(page).locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
}

export async function topicVersion(page: Page): Promise<number> {
  return Number((await understanding(page).locator("[data-reflected-cursor] > p").first().innerText()).match(/Topic v(\d+) ·/)![1]);
}

/** Submits the open check form and returns the browser's request body and the server response. */
export async function runBreadthDepthCheck<P, S>(page: Page): Promise<{ payload: P; response: S }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("check_topic_breadth_depth")),
    checkForm(page).getByRole("button", { name: "Run check", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  return { payload: response.request().postDataJSON() as P, response: await response.json() as S };
}

export async function openReview(block: Locator, name: "Review proposed questions" | "Review again"): Promise<Locator> {
  await block.getByRole("button", { name, exact: true }).click();
  const review = reviewForm(block);
  await expect(review).toBeVisible();
  return review;
}

/** Submits the review and returns the browser's request body, the server response and the request. */
export async function adoptKeyQuestions<P, S>(page: Page, review: Locator): Promise<{ payload: P; response: S; request: Request }> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("adopt_key_questions")),
    review.getByRole("button", { name: "Add to my understanding check", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  return { payload: response.request().postDataJSON() as P, response: await response.json() as S, request: response.request() };
}

/** Submits the S-07 check form and returns the RecordAlignment action the browser sent. */
export async function submitUnderstanding<A>(page: Page, target: Locator): Promise<A> {
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes("submit_understanding")),
    target.getByRole("button", { name: "Check understanding", exact: true }).click(),
  ]);
  expect(response.ok()).toBe(true);
  await expect(target.getByRole("status")).toHaveText("Committed.");
  const action = response.request().postDataJSON() as { request: { action: { RecordAlignment: A } } };
  return action.request.action.RecordAlignment;
}

/** The reasons of one attention list, sorted, to compare a viewer's items as a set. */
export const attentionReasons = (list: { items: { reason: string }[] }) => list.items.map(item => item.reason).sort();

/** The private Q&A article whose question is exactly `question`. */
export const qaArticle = (page: Page, question: string) => privatePanel(page).getByRole("article").filter({ has: page.getByText(question, { exact: true }) });

// Decision officialization (5.1).
export const decisionPanel = (page: Page) => page.locator('[data-component="consensus-panel"]');
export const officialContent = (page: Page) => page.locator('[data-component="official-content"]');

type SeedTopic = { owner: string; title: string; purpose: string; members: string[]; related: { handle: string; reason: string }[] };

/** Seeds one processing-approved tracer topic under `key`, adding the consultant account when it takes part, and returns its id. */
export function seedTopic(directory: string, key: string, topic: SeedTopic): string {
  const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  const people = [topic.owner, ...topic.members, ...topic.related.map(member => member.handle)];
  if (people.includes("tracer_consultant")) fixture.accounts.push({ handle: "tracer_consultant", password_env: "TRACER_CONSULTANT_PASSWORD" });
  fixture.topics = [{ key, ...topic }];
  fixture.data_processing.approved_topics = [key];
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(fixture));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const id: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  if (!id) throw new Error(`Seed CLI omitted topic ${key}`);
  return id;
}

/** Submits an S-07 or S-08 form, then waits for its committed status and the panel's refreshed read. */
export async function submitTo(page: Page, target: Locator, name: string, kind: "understanding" | "agreement"): Promise<{ target_id: string }> {
  // Register both listeners before submitting: the refreshed read starts as soon as the commit completes.
  const refresh = page.waitForResponse(response => response.ok() && response.url().includes(`read_topic_${kind}_reflected`));
  const [response] = await Promise.all([
    page.waitForResponse(candidate => candidate.request().method() === "POST" && candidate.url().includes(`submit_${kind}`)),
    target.getByRole("button", { name, exact: true }).click(),
  ]);
  expect(response.ok(), await response.text()).toBe(true);
  const result = await response.json() as { target_id: string };
  // A successful first proposal replaces its form with the revision form.
  if (name !== "Propose decision wording") await expect(target.getByRole("status")).toHaveText("Committed.");
  await (await refresh).finished();
  const panel = kind === "understanding" ? understanding(page) : decisionPanel(page);
  await expect(panel.locator("[data-reflected-cursor]")).toHaveAttribute("data-reflected-cursor", /.+/);
  return result;
}

export async function fillStatement(target: Locator, position: "Agree" | "Dissent" | "Hold", audience: "Holder" | "RelatedMembers", reason: string) {
  await target.getByRole("combobox", { name: "Statement on this decision", exact: true }).selectOption(position);
  await target.getByRole("combobox", { name: "Reason visibility", exact: true }).selectOption(audience);
  await target.getByLabel("Reason", { exact: true }).fill(reason);
}

/** Answers the topic's one shared key question in S-07 and waits until the check is Aligned at the panel's topic version. */
export async function checkUnderstanding(page: Page, question: string, answer: string, reason: string) {
  const check = await form(understanding(page), "Check understanding");
  await check.getByLabel(question, { exact: true }).fill(answer);
  await check.getByLabel("Reason", { exact: true }).fill(reason);
  await submitTo(page, check, "Check understanding", "understanding");
  await expect(latestCheck(page).locator("p").first()).toHaveText(`Aligned at Topic v${await topicVersion(page)}.`);
}

export type OfficialRead<T> = { value: T; text: string; cursor: string };

/** Switches a closed S-02 official view on and returns the official content read it applied (picked by `data-reflected-cursor`). */
export async function openOfficialView<T>(page: Page): Promise<OfficialRead<T>> {
  const reads = new Map<string, OfficialRead<T>>();
  const remember = async (response: Response) => {
    if (!response.ok() || !response.url().includes("read_official_content_reflected")) return;
    // A read still in flight when the page closes rejects; that must not fail the test.
    const dto = await response.json().catch(() => null);
    if (dto?.status === "ready") reads.set(dto.cursor, { value: dto.value, text: JSON.stringify(dto), cursor: dto.cursor });
  };
  page.on("response", remember);
  try {
    const toggle = page.getByRole("button", { name: "Official view", exact: true });
    await expect(toggle).toHaveAttribute("aria-pressed", "false");
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
    await expect(officialContent(page)).toHaveAttribute("data-hydrated", "true");
    let applied: OfficialRead<T> | undefined;
    await expect.poll(async () => {
      const cursor = await officialContent(page).locator("[data-reflected-cursor]").getAttribute("data-reflected-cursor");
      applied = cursor ? reads.get(cursor) : undefined;
      return applied !== undefined;
    }).toBe(true);
    return applied!;
  } finally {
    page.off("response", remember);
  }
}
