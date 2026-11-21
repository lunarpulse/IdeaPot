import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { expect as baseExpect, test } from "@playwright/test";
import type { Page, Request } from "@playwright/test";
import { decisionPanel as panel, form, goToArea, materialBody, openDecision, openPrivatePanel, privatePanel, ready, readyDecisionHydrated, recordAnchor, recordTail, settledTopicText, sharingPreview, shownTopicVersion, signIn, workbench, workbenchRoot } from "./support";

const cli = process.env.IDEAPOT_CLI;
const handles = ["tracer_owner", "tracer_observer"];
const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD];
if (!cli || passwords.some(value => !value)) throw new Error("Set IDEAPOT_CLI and both tracer passwords");
const expect = baseExpect.configure({ timeout: 15_000 });

test("Only-me revision stays private; active sharing blocks it until sharing stops", async ({ browser }) => {
  test.setTimeout(180_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-private-revision-"));
  const contexts = await Promise.all(handles.map(() => browser.newContext()));
  try {
    const unique = randomUUID();
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.topics = ["a", "b"].map(key => ({ key: `${key}-${unique}`, owner: handles[0], title: `Private revision ${key} ${unique}`, purpose: "Review private evidence without changing shared context", members: [handles[1]], related: [] }));
    fixture.data_processing.approved_topics = fixture.topics.map((topic: { key: string }) => topic.key);
    const fixturePath = join(directory, "fixture.json");
    writeFileSync(fixturePath, JSON.stringify(fixture));
    const seeded = JSON.parse(execFileSync(cli!, ["seed", "--fixture", fixturePath, "--json"], { encoding: "utf8", env: process.env }));
    const topic = seeded.topics.find((entry: { key: string }) => entry.key === `a-${unique}`).topic_id;
    const other = seeded.topics.find((entry: { key: string }) => entry.key === `b-${unique}`).topic_id;
    const title = `Private memo ${unique}`;
    const material = workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "memo.md", title, body: "# Private version one", audience: "Only me", original_location: null, source_revision: null, authored_at_micros: null } }).target_id;
    const claim = workbench(directory, topic, handles[0], { RecordClaim: { body: "Claim with private evidence", form: "Claim", state: "Uncertainty", evidence: [{ material_id: material, version: 1 }], condition: null, scope: null, review_result: null } }).target_id;
    const [owner, member] = await Promise.all(contexts.map(context => context.newPage()));
    for (const [index, page] of [owner, member].entries()) await signIn(page, handles[index], passwords[index]!, { waitHydrated: false });
    await openDecision(member, other, readyDecisionHydrated);
    const otherVersion = await shownTopicVersion(panel(member));
    await goToArea(member, "evidence");
    const otherText = await workbenchText(member);
    await openDecision(owner, topic, readyDecisionHydrated);
    // Capture the actual server-function request, rather than guessing its URL/encoding.
    const loaded = member.waitForResponse(response => response.url().includes("read_topic_workbench_reflected") && response.ok());
    await openDecision(member, topic, readyDecisionHydrated);
    const request = (await loaded).request();
    const beforeDto = await dto(member, request);
    const beforeVersion = await shownTopicVersion(panel(member));
    await goToArea(member, "evidence");
    const card = member.locator(`#${recordAnchor("claim", claim)}`);
    const beforeCard = await card.innerText();
    const beforeText = await settledTopicText(member, workbenchRoot(member));
    const beforeCursor = await workbenchRoot(member).getAttribute("data-reflected-cursor");
    await startProbe(member);
    await expect.poll(() => notifications(member)).toHaveLength(1);
    const initialNotifications = await notifications(member);
    await goToArea(owner, "evidence");
    const record = owner.locator(`#${recordAnchor("material", material)}`);
    const revision = await form(record, "Register new version");
    await revision.getByLabel("Markdown file", { exact: true }).setInputFiles({ name: "memo.md", mimeType: "text/markdown", buffer: Buffer.from("# Private version two") });
    await revision.getByLabel("Reason for new version", { exact: true }).fill("Private evidence corrected");
    await revision.getByRole("button", { name: "Register new version", exact: true }).click();
    await expect(record).toContainText("Version 2");
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`).getByText("Cited material revised: v1 → v2 (your Only-me material) — review needed", { exact: true })).toBeVisible();
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`)).toContainText("Uncertainty");
    await goToArea(owner, "decision");
    expect(await shownTopicVersion(panel(owner))).toBe(beforeVersion);
    await goToArea(owner, "evidence");
    await record.getByText("Version history", { exact: true }).click();
    await expect(record).toContainText("Reason: Private evidence corrected");
    await record.getByRole("button", { name: "Open version 1", exact: true }).click();
    await expect(materialBody(record)).toHaveText("# Private version one");
    await expect(record.getByText("Showing version 1; the current version is 2.", { exact: true })).toBeVisible();
    await record.getByRole("button", { name: "Open version 2", exact: true }).click();
    await expect(materialBody(record)).toHaveText("# Private version two");
    expect(await dto(member, request)).toBe(beforeDto);
    expect(await card.innerText()).toBe(beforeCard);
    expect(await settledTopicText(member, workbenchRoot(member))).toBe(beforeText);
    expect(await workbenchRoot(member).getAttribute("data-reflected-cursor")).toBe(beforeCursor);
    await goToArea(member, "decision");
    expect(await shownTopicVersion(panel(member))).toBe(beforeVersion);
    expect(await notifications(member)).toEqual(initialNotifications);
    // The page names the private material neither by its id nor by its pseudonym's tail (AD-8).
    await expectNoSecrets(member, [title, material, recordTail(material), "Private evidence corrected", "your Only-me material"]);
    await goToArea(member, "evidence");
    await expectNoSecrets(member, [title, material, recordTail(material), "Private evidence corrected", "your Only-me material"]);
    // A visible later event is a processing barrier: the stream must not have
    // delivered a hidden revision before it, on either PostgreSQL or Turso.
    const barrier = `Visible barrier ${unique}`;
    workbench(directory, topic, handles[0], { RegisterMaterial: { filename: "barrier.md", title: barrier, body: "# Public barrier", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null } });
    await expect(member.getByRole("heading", { name: barrier, exact: true })).toBeVisible();
    await expect.poll(() => notifications(member)).toHaveLength(2);
    expect((await notifications(member)).slice(1)).toEqual([expect.objectContaining({ kind: "material", topic_id: topic })]);

    // Share is a sibling of the material article, not a descendant.
    await owner.locator(`#${recordAnchor("share-material", material)}`).click();
    const preview = sharingPreview(owner);
    await preview.getByRole("checkbox", { name: handles[1], exact: true }).check();
    await preview.getByRole("button", { name: "Share", exact: true }).click();
    await expect(owner.getByRole("status").filter({ hasText: /^Shared\.$/ })).toBeVisible();
    await expect(member.locator(`#${recordAnchor("material", material)}`)).toContainText("Version 2");
    // Fresh pages settle server-backed baselines before the rejected command.
    for (const page of [owner, member]) { await page.reload(); await ready(page); }
    const sharedBefore = await dto(member, request);
    const ownerBefore = await dto(owner, request);
    const result = spawnSync(cli!, ["admin", "workbench", "--as", handles[0], "--command", commandFile(directory, topic, revise(material, 2))], { encoding: "utf8", env: process.env });
    expect(result.error).toBeUndefined();
    expect(result.status).not.toBeNull();
    expect(result.status).not.toBe(0);
    // CLI errors intentionally hide the application message; prove no write.
    expect(await dto(owner, request)).toBe(ownerBefore);
    expect(await dto(member, request)).toBe(sharedBefore);
    await member.reload(); await ready(member);
    await expect(member.locator(`#${recordAnchor("material", material)}`)).toContainText("Version 2");
    await expect(member.locator(`#${recordAnchor("material", material)}`)).not.toContainText("Version 3");
    // The member's own shares are in the private panel (the reload above started it closed).
    await openPrivatePanel(owner);
    const ownShares = privatePanel(owner).getByRole("region", { name: "Your shares", exact: true });
    // Own-share items show a current-body excerpt and recipients, not title.
    const sharedRecord = ownShares.getByRole("listitem").filter({ hasText: "# Private version two" }).filter({ hasText: handles[1] });
    await expect(sharedRecord).toHaveCount(1);
    await sharedRecord.getByRole("button", { name: "Stop sharing", exact: true }).click();
    await expect(ownShares).toContainText("Content already read is not recalled.");
    await ownShares.getByRole("button", { name: "Confirm stop sharing", exact: true }).click();
    await expect(owner.getByRole("status").filter({ hasText: /^Sharing stopped\.$/ })).toBeVisible();
    await expect(sharedRecord).toHaveCount(0);
    await expect(member.locator(`#${recordAnchor("material", material)}`)).toHaveCount(0);
    workbench(directory, topic, handles[0], revise(material, 2));
    await expect(owner.locator(`#${recordAnchor("material", material)}`)).toContainText("Version 3");
    await expect(owner.locator(`#${recordAnchor("claim", claim)}`).getByText("Cited material revised: v1 → v3 (your Only-me material) — review needed", { exact: true })).toBeVisible();
    await openDecision(member, other, readyDecisionHydrated);
    expect(await shownTopicVersion(panel(member))).toBe(otherVersion);
    await goToArea(member, "evidence");
    expect(await workbenchText(member)).toBe(otherText);
  } finally {
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  }
});

function revise(material_id: string, version: number) {
  return { ReviseMaterial: { material_id, version, filename: "memo.md", body: "# Private version three", reason: "Private correction after stopping sharing" } };
}
function commandFile(directory: string, topic_id: string, action: unknown) {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: randomUUID(), topic_id, action }));
  return path;
}
async function workbenchText(page: Page) {
  const workbench = workbenchRoot(page);
  // The independent panels read asynchronously after navigation; compare only the settled page.
  await expect(workbench).not.toContainText("Reading shared content…");
  // The read time is the context header's freshness line, outside the area root, so the text has none to normalize.
  return settledTopicText(page, workbench);
}
/** Neither the page source nor the accessibility tree of the area `page` shows contains any of `secrets`. */
async function expectNoSecrets(page: Page, secrets: string[]) {
  for (const surface of [await page.content(), await page.locator("body").ariaSnapshot()]) {
    for (const secret of secrets) expect(surface).not.toContain(secret);
  }
}
async function dto(page: Page, request: Request) {
  // Replay only the RPC shape, using this page's session (never copied cookies).
  const reflected = await page.evaluate(async input => {
    const response = await fetch(input.url, { method: input.method, headers: { "Content-Type": input.contentType }, body: input.body });
    if (!response.ok) throw new Error("Workbench read failed");
    return response.json();
  }, { url: request.url(), method: request.method(), contentType: request.headers()["content-type"] ?? "application/json", body: request.postData() });
  expect(reflected.status).toBe("ready");
  // The delivery cursor is outside this DTO. Only the time of this read is
  // volatile; keep all persisted timestamps, versions, counts, and identities.
  const substantive = { ...reflected.value };
  delete substantive.read_at_micros;
  return JSON.stringify(substantive);
}
async function notifications(page: Page): Promise<unknown[]> {
  return page.evaluate(() => {
    // This property is initialized by startProbe in this same page.
    const state = window as unknown as { privateRevisionEvents: unknown[] };
    return state.privateRevisionEvents;
  });
}
async function startProbe(page: Page) {
  await page.evaluate(async () => {
    const state = window as unknown as { privateRevisionEvents: unknown[] };
    state.privateRevisionEvents = [];
    const response = await fetch("/api/events");
    if (!response.ok || !response.body) throw new Error("Notification stream unavailable");
    const reader = response.body.getReader();
    void (async () => {
      const decoder = new TextDecoder();
      let pending = "";
      while (true) {
        const { value, done } = await reader.read();
        if (done) return;
        pending += decoder.decode(value, { stream: true });
        let boundary: number;
        while ((boundary = pending.indexOf("\n\n")) >= 0) {
          const frame = pending.slice(0, boundary); pending = pending.slice(boundary + 2);
          const data = frame.split("\n").find(line => line.startsWith("data: "))?.slice(6);
          if (data) state.privateRevisionEvents.push(JSON.parse(data));
        }
      }
    })();
  });
}
