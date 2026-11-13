import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { contextHeader, disclosure, freshness, noLeaks, openEvidence, readAgainButton, readyWorkbenchCursor, routes, signIn, summaryOf, workspaceNav } from "./support";

const cli = process.env.IDEAPOT_CLI;
const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
const consultantPassword = process.env.TRACER_CONSULTANT_PASSWORD;
if (!cli || !ownerPassword || !observerPassword || !consultantPassword) {
  throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");
}
const notCurrent = "Not current: updates could not be loaded. Your current view has been kept.";

type Notification = { schema_version: number; kind: string; topic_id: string | null; cursor: string };
declare global {
  interface Window {
    liveMarker?: string;
    probeEvents: { id: string; event: string; notification: Notification }[];
    probeAbort?: AbortController;
  }
}

test("cross-process notifications refresh authorized views, replay and revoke without navigation", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-live-"));
  const unique = randomUUID();
  const title = `Live topic ${unique}`;
  const secret = `Only-me source ${unique}`;
  const unrelated = `Unrelated topic source ${unique}`;
  const observerContext = await browser.newContext();
  const consultantContext = await browser.newContext();
  try {
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "live-updates.json"), "utf8"));
    fixture.topics[0].key += unique;
    fixture.topics[0].title = title;
    fixture.topics[1].key += unique;
    fixture.topics[1].title += unique;
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
    const topic = seeded.topics[0].topic_id as string;
    const privateTopic = seeded.topics[1].topic_id as string;
    const ownerId = seeded.people.find((entry: { handle: string }) => entry.handle === "tracer_owner").account_id as string;
    const observer = await observerContext.newPage();
    const consultant = await consultantContext.newPage();
    await signIn(observer, "tracer_observer", observerPassword!, { defaultTimeout: null });
    await signIn(consultant, "tracer_consultant", consultantPassword!, { defaultTimeout: null });
    const overview = await consultantContext.newPage();
    await overview.goto(routes.home());
    await expect(overview.getByRole("heading", { name: title, exact: true })).toBeVisible();
    for (const page of [observer, consultant]) {
      await openEvidence(page, topic, readyWorkbenchCursor);
      await page.evaluate(marker => { window.liveMarker = marker; }, unique);
    }

    await probe(observer);
    await expect.poll(() => observer.evaluate(() => window.probeEvents.length)).toBe(1);
    expect((await events(observer))[0].notification).toMatchObject({ kind: "resync", topic_id: null });
    const hidden = register(directory, topic, secret, "Only me");
    register(directory, privateTopic, unrelated, "Topic members");
    const visibleTitle = `Visible source ${unique}`;
    const visible = register(directory, topic, visibleTitle, "Topic members");
    expect(visible.cursor).toBeTruthy();
    expect(visible.cursor).not.toMatch(/^\d+$/);
    await expect(observer.getByRole("heading", { name: visibleTitle, exact: true })).toBeVisible();
    await expect.poll(() => observer.evaluate(() => window.probeEvents.length)).toBe(2);
    const firstBatch = await events(observer);
    expect(firstBatch.slice(1).map(entry => entry.notification)).toEqual([
      expect.objectContaining({ schema_version: 1, kind: "material", topic_id: topic }),
    ]);
    await noLeaks(observer, [secret, hidden.target_id, unrelated, privateTopic]);
    expect(await observer.evaluate(() => window.liveMarker)).toBe(unique);

    // A draft's baseline and focus survive ordinary invalidation.
    const revision = disclosure(observer, "Revise purpose");
    await summaryOf(revision).click();
    const draft = revision.getByRole("form", { name: "Revise purpose", exact: true });
    await draft.getByLabel("Purpose", { exact: true }).fill("Preserved draft");
    await draft.getByLabel("Change reason").fill("My change");
    await draft.getByLabel("Purpose", { exact: true }).focus();
    // A failed background read must not unmount the edited workbench.
    await observer.route("**/*load_topic_ai_reflected*", route => route.abort("failed"), { times: 1 });
    workbench(directory, topic, { RevisePurpose: { purpose_version: 1, purpose: "New server purpose", reason: "External revision" } });
    await expect(contextHeader(observer)).toContainText("New server purpose");
    await expect(draft.getByLabel("Purpose", { exact: true })).toHaveValue("Preserved draft");
    await expect(draft.getByLabel("Purpose", { exact: true })).toBeFocused();
    // The failed topic read leaves the view in place and the header says it is not current until it is read again.
    await expect(freshness(observer)).toHaveText(notCurrent);
    await observer.unroute("**/*load_topic_ai_reflected*");
    await readAgainButton(observer).click();
    await expect(freshness(observer)).not.toHaveText(notCurrent);
    await expect(freshness(observer)).toHaveText("Up to date");
    await expect(draft.getByLabel("Purpose", { exact: true })).toHaveValue("Preserved draft");
    await draft.getByRole("button", { name: "Revise purpose", exact: true }).click();
    await expect(draft.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    const [repeatedSubmission] = await Promise.all([
      observer.waitForResponse(response => response.url().includes("submit_workbench") && response.request().method() === "POST"),
      draft.getByRole("button", { name: "Revise purpose", exact: true }).click(),
    ]);
    expect(repeatedSubmission.ok()).toBe(false);
    await expect(draft.getByRole("alert")).toContainText("changed since you loaded it; reload to compare");
    await expect(contextHeader(observer)).toContainText("New server purpose");

    // Disconnect the actual app connection, commit in another process, and
    // independently prove the Last-Event-ID response's first and replay frames.
    await expect.poll(async () => (await events(observer)).filter(entry => entry.notification.kind === "topic").length).toBe(1);
    const lastToken = (await events(observer)).at(-1)!.id;
    await observerContext.setOffline(true);
    const replayTitle = `While disconnected ${unique}`;
    register(directory, topic, replayTitle, "Topic members");
    await observerContext.setOffline(false);
    await probe(observer, lastToken);
    await expect.poll(() => observer.evaluate(() => window.probeEvents.length)).toBe(2);
    const replayed = await events(observer);
    expect(replayed[0].notification).toMatchObject({ kind: "access_recheck", topic_id: null });
    expect(replayed[1].notification).toMatchObject({ kind: "material", topic_id: topic });
    await expect(observer.getByRole("heading", { name: replayTitle, exact: true })).toBeVisible();
    expect(await observer.evaluate(() => window.liveMarker)).toBe(unique);

    const good = replayed[1].id;
    const forged = (good[0] === "A" ? "B" : "A") + good.slice(1);
    await probe(observer, forged);
    await expect.poll(() => observer.evaluate(() => window.probeEvents.length)).toBe(1);
    expect((await events(observer))[0].notification).toMatchObject({ kind: "access_recheck", topic_id: null });
    const barrierTitle = `After forged cursor ${unique}`;
    register(directory, topic, barrierTitle, "Topic members");
    await expect.poll(() => observer.evaluate(() => window.probeEvents.length)).toBe(2);
    await expect(observer.getByRole("heading", { name: barrierTitle, exact: true })).toBeVisible();
    for (const entry of await events(observer)) {
      expect(entry.event).toBe("change");
      expect(entry.id).toBe(entry.notification.cursor);
      expect(entry.id).not.toMatch(/^\d+$/);
    }

    await probe(consultant);
    await expect.poll(() => consultant.evaluate(() => window.probeEvents.length)).toBe(1);
    // Positive control: before the revocation the shell names the topic in the navigation, the header and the page title (it reads its list asynchronously), so the removal below is an observed change.
    await expect(workspaceNav(consultant).getByText(title, { exact: true })).toBeVisible();
    await expect(contextHeader(consultant).getByRole("heading", { level: 1, name: title, exact: true })).toBeVisible();
    await expect(consultant).toHaveTitle(`Evidence and claims · ${title} · IdeaPot`);
    execFileSync(cli!, ["admin", "topic-member", "remove", "--topic", topic, "--actor-id", ownerId, "--member-handle", "tracer_consultant"], { env: process.env, stdio: ["ignore", "pipe", "pipe"] });
    await expect(consultant.getByRole("heading", { name: "Topic unavailable", exact: true })).toBeVisible();
    // The shell's own topic information goes with the access: navigation, header and page title.
    await expect(workspaceNav(consultant).getByText(title, { exact: true })).toHaveCount(0);
    await expect(contextHeader(consultant)).toHaveCount(0);
    await expect(consultant).toHaveTitle("IdeaPot");
    expect(await consultant.evaluate(() => window.liveMarker)).toBe(unique);
    await expect(overview.getByRole("heading", { name: title, exact: true })).toHaveCount(0);
    await expect.poll(() => consultant.evaluate(() => window.probeEvents.length)).toBe(2);
    const revoked = (await events(consultant))[1].notification;
    expect(revoked).toMatchObject({ kind: "access_recheck", topic_id: null });
    expect(Object.keys(revoked).sort()).toEqual(["cursor", "kind", "schema_version", "topic_id"]);
    await noLeaks(consultant, [title, visibleTitle, replayTitle, barrierTitle, secret, hidden.target_id]);
    const unavailable = await consultant.locator("main").innerText();
    await consultant.goto(routes.evidence(randomUUID()));
    await expect(consultant.locator("main")).toHaveText(unavailable, { useInnerText: true });
    await noLeaks(overview, [title]);
  } finally {
    await Promise.all([observerContext.close(), consultantContext.close()]);
    rmSync(directory, { recursive: true, force: true });
  }
});

function workbench(directory: string, topic: string, action: unknown): { target_id: string; cursor: string } {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id: topic, action }));
  return JSON.parse(execFileSync(cli!, ["admin", "workbench", "--as", "tracer_owner", "--command", path], { encoding: "utf8", env: process.env, stdio: ["ignore", "pipe", "pipe"] }));
}
function register(directory: string, topic: string, title: string, audience: string) {
  return workbench(directory, topic, { RegisterMaterial: { filename: "live.md", title, body: `# ${title}`, audience, original_location: null, source_revision: null, authored_at_micros: null } });
}
async function events(page: Page) { return page.evaluate(() => window.probeEvents); }
async function probe(page: Page, lastEventId?: string) {
  await page.evaluate(async token => {
    window.probeAbort?.abort();
    const controller = new AbortController();
    window.probeAbort = controller;
    window.probeEvents = [];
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
            window.probeEvents.push({ id: lines.find(line => line.startsWith("id: "))?.slice(4) ?? "", event: lines.find(line => line.startsWith("event: "))?.slice(7) ?? "", notification: JSON.parse(data) });
          }
        }
      } catch (error) {
        if (!controller.signal.aborted && navigator.onLine) throw error;
      } finally { reader.releaseLock(); }
    })();
  }, lastEventId);
}
