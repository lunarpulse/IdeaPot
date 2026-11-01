import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { writeFileSync } from "node:fs";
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

export function register(directory: string, topic: string, title: string) {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id: topic, action: { RegisterMaterial: { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } } }));
  return JSON.parse(run(["admin", "workbench", "--as", "tracer_owner", "--command", path]));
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
