import { createHash, randomBytes, randomUUID } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Locator, Page, Request, Response } from "@playwright/test";
import {
  adoptNewer, attentionItems, attentionRead, cliLive, confirmMaterialShare, connectorItem, connectorItemLines, connectorItemOf, connectorItemsOf, connectorLink,
  connectorLinkLabel, connectorSecret, connectorSentences, containsJsonString, copyConfirmation, fakeDocument, fakeGitBranch, fakeGitCommit, fakeGitRemoveCommit, fakeRemove,
  fakeSlackChannel, fakeSlackMessage, fakeSlackPatch, fakeSlackTokens, fakeSlackUser, followConnectorLink, gitPreview, gitRegister, gitRegistered, gitSecretFile, grantChannelScope,
  grantGitScope, grantScope, importAgain, itemLines, markRead, materialAction, newerVersionText, noLeaks, notified, onlinePreview, onlineRegister, onlineRegistered, openEvidence,
  openHome, openMaterialShare, openTopicAttention, probe, recordAnchor, refreshOnline, registerMaterial, revokeScope, routes, run, signIn, slackPreview, slackRegister, slackRegistered,
  slackSecretFile, stopSharingTo, events, permissionPanel,
} from "./support";
import type { AttentionListRead, ConnectorSentences, FakeDocument } from "./support";

// The fake source's checked-in documents; each test serves copies under its own unique paths, branches and channels through the control APIs, so reruns
// and the two backend profiles never share a resource, and only added tokens are ever written.
const documents = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-web.json"), "utf8")).documents as Record<string, FakeDocument>;
const tracerDocument = documents["/docs/tracer.md"];
if (!tracerDocument?.body?.includes("\r\n")) throw new Error("The connector fixture's /docs/tracer.md must use CRLF line endings");

// The allowed connections (`config/connectors-e2e.json`) as the options name them, the Git repository the topic is granted `/docs/` of and the workspace
// a Slack permalink names; the thread's first message and its one reply sit at the messages' own times.
const docsSource = "Fake team docs — Connection-internal document";
const docsOrigin = "http://connector-fake:8090";
const gitSource = "Fake Git host";
const handbook = "team/handbook";
const slackSource = "Fake Slack";
const workspace = "https://fake-workspace.slack.test";
const root = "1762765920.000100";
const reply = "1762766040.000200";
const granted = "connector scope grant recorded";
const revoked = "connector scope revoke recorded";
/** The fixed reason a source that answers 5xx is described with, which no item may carry. */
const unreachableReason = "The source could not be reached or reported an error";

const passwords = { owner: process.env.TRACER_OWNER_PASSWORD, observer: process.env.TRACER_OBSERVER_PASSWORD, consultant: process.env.TRACER_CONSULTANT_PASSWORD };
if (!process.env.IDEAPOT_CLI || Object.values(passwords).some(value => !value)) throw new Error("Set IDEAPOT_CLI and all three TRACER account passwords");

type Handles = { registrant: string; recipient: string; bystander: string };
/** The pages of one viewer's lists: the topic's overview (`scope` its id) and the home list (`scope` null). */
type Listed = { page: Page; scope: string | null };
type Online = {
  directory: string; unique: string; tag: string; topic: string; title: string; ownerId: string; handles: Handles; paths: string[]; close: () => Promise<void>;
  registrant: Page; ownerList: Page; ownerHome: Page; recipientList: Page; recipientHome: Page; bystanderList: Page; bystanderHome: Page;
  ownerSide: Listed[]; recipientSide: Listed[]; bystanderSide: Listed[];
};
type Registered = { id: string; record: Locator; title: string };
type Served = Registered & { path: string; address: string };

const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");

/**
 * A topic whose registrant owns it, with `recipient` and `bystander` as members. Every account is made for the test alone: the per-member connector
 * admission window is never spent from the shared `tracer_owner`, and the items a test leaves stay on accounts nothing else reads. Each viewer has a
 * page on the topic's overview and one on the home list, both kept open so an item appears and ends there without a reload; the registrant also
 * has the evidence area, where the connector actions are.
 */
async function open(browser: Browser, label: string, { git = false, slack = false } = {}): Promise<Online> {
  const directory = mkdtempSync(join(tmpdir(), `ideapot-connector-attention-${label}-`));
  const unique = randomUUID();
  const tag = unique.slice(0, 8);
  const handles: Handles = { registrant: `ca_registrant_${tag}`, recipient: `ca_recipient_${tag}`, bystander: `ca_bystander_${tag}` };
  const contexts = await Promise.all([0, 1, 2].map(() => browser.newContext()));
  const paths: string[] = [];
  const close = async () => {
    await Promise.allSettled(paths.map(path => fakeRemove(path)));
    await Promise.all(contexts.map(context => context.close()));
    rmSync(directory, { recursive: true, force: true });
  };
  try {
    const key = `connector-attention-${label}-${unique}`;
    const title = `Connector attention ${label} ${unique}`;
    const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
    fixture.accounts = [
      { handle: handles.registrant, password_env: "TRACER_OWNER_PASSWORD" }, { handle: handles.recipient, password_env: "TRACER_OBSERVER_PASSWORD" },
      { handle: handles.bystander, password_env: "TRACER_CONSULTANT_PASSWORD" },
    ];
    fixture.topics = [{
      key, owner: handles.registrant, title, purpose: `Tell members what changed at the source ${unique}`,
      members: [handles.recipient, handles.bystander], related: [{ handle: handles.registrant, reason: `Owns the sources ${unique}` }],
    }];
    fixture.data_processing.approver = handles.registrant;
    fixture.data_processing.approved_topics = [key];
    const path = join(directory, `${randomUUID()}.json`);
    writeFileSync(path, JSON.stringify(fixture));
    const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
    const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
    const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles.registrant)?.account_id;
    if (!topic || !ownerId) throw new Error(`Seed CLI omitted ${key}`);
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin)).toBe(granted);
    if (git) {
      connectorSecret(gitSecretFile, `ideapot-git-${randomUUID()}`);
      grantGitScope(topic, ownerId, "fake-git", handbook, "/docs/");
    }
    if (slack) {
      const token = `ideapot-slack-${randomBytes(16).toString("hex")}`;
      connectorSecret(slackSecretFile, token);
      await fakeSlackTokens([token]);
    }
    const [registrant, ownerList, ownerHome] = await Promise.all([0, 1, 2].map(() => contexts[0].newPage()));
    const [recipientList, recipientHome] = await Promise.all([0, 1].map(() => contexts[1].newPage()));
    const [bystanderList, bystanderHome] = await Promise.all([0, 1].map(() => contexts[2].newPage()));
    await signIn(registrant, handles.registrant, passwords.owner!);
    await signIn(recipientList, handles.recipient, passwords.observer!);
    await signIn(bystanderList, handles.bystander, passwords.consultant!);
    await openEvidence(registrant, topic);
    return {
      directory, unique, tag, topic, title, ownerId, handles, paths, close, registrant, ownerList, ownerHome, recipientList, recipientHome, bystanderList, bystanderHome,
      ownerSide: [{ page: ownerList, scope: topic }, { page: ownerHome, scope: null }],
      recipientSide: [{ page: recipientList, scope: topic }, { page: recipientHome, scope: null }],
      bystanderSide: [{ page: bystanderList, scope: topic }, { page: bystanderHome, scope: null }],
    };
  } catch (error) {
    await close();
    throw error;
  }
}

/** Loads the topic's overview or the home list and returns the read it drew. */
const topicList = (page: Page, topic: string) => openTopicAttention<AttentionListRead>(page, topic);
async function homeList(page: Page): Promise<AttentionListRead> {
  const read = attentionRead<AttentionListRead>(page, null, () => true);
  await openHome(page);
  return (await read).list;
}
/** Loads every list of `side` afresh. */
const loadSide = (online: Online, side: Listed[]) =>
  Promise.all(side.map(({ page, scope }) => (scope === null ? homeList(page) : topicList(page, online.topic))));

/** The next settled read of each list of `side` that has an item for the material `id` saying `reason`: start it before the change. */
const appears = (side: Listed[], id: string, reason: string) =>
  Promise.all(side.map(({ page, scope }) => attentionRead<AttentionListRead>(page, scope, list => connectorItemOf(list, id)?.reason === reason)));


/** The item `id` on a list page: drawn without a reload, its lines as that list draws them, and its link to the material's record in the evidence area. */
async function expectItem(online: Online, { page, scope }: Listed, id: string, sentences: ConnectorSentences, { read = false } = {}): Promise<void> {
  const item = connectorItem(page, id);
  await expect(item).toHaveCount(1, cliLive);
  await expect(itemLines(item)).toHaveText(connectorItemLines(sentences, { topicTitle: scope === null ? online.title : undefined, read }), cliLive);
  await expect(connectorLink(item)).toHaveAttribute("href", `${routes.evidence(online.topic)}#${recordAnchor("material", id)}`);
}

/**
 * What an item may carry: fixed sentences and a version number. Nothing of the material's title, location, provider, marker, digest or the source's
 * reason is in the read, and its identifier is there once, in the link's anchor.
 */
function expectCarriesNothing(read: { list: AttentionListRead; text: string }, id: string, secrets: string[]): void {
  for (const item of connectorItemsOf(read.list)) {
    for (const secret of secrets) expect(containsJsonString({ ...item, links: [] }, secret)).toBe(false);
  }
  for (const secret of secrets) expect(read.text.includes(secret)).toBe(false);
  expect(read.text.split(id).length - 1).toBe(1);
}

/**
 * Positive fence for viewers who must see nothing, started BEFORE the change under test: the viewers' lists are read as they are and their own
 * notification streams opened, and the returned check then registers a later Topic members material, whose frame reaches the streams, and takes the
 * first frame-driven read sent after that commit. What those lists show is what the change left them: the very item keys they had, no connector item in the
 * reads, in the lists or anywhere on their pages, and no frame kind but the topic's own `topic` frames and the fence's one `material` frame.
 */
async function watch(online: Online, watchers: Listed[]): Promise<(label: string, secrets: string[]) => Promise<void>> {
  const before = (await loadSide(online, watchers)).map(list => list.items.map(item => item.item_key).sort());
  for (const { page } of watchers) await probe(page);
  return async (label, secrets) => {
    const title = `Attention fence ${label} ${online.unique}`;
    // The app's own stream decides which frame a read is under, so a read is matched by what is certain: it was sent after the fence's commit
    // returned (it reads the state the commit left) and it is frame-driven (it carries a minimum).
    let committed = false;
    const reads = watchers.map(({ page, scope }) => {
      const afterCommit = new Set<Request>();
      const seen: { minimum: string; text: string }[] = [];
      const isRead = (request: Request) => request.method() === "POST" && request.url().includes("read_attention_reflected") && (request.postDataJSON()?.topic_id ?? null) === scope;
      const sent = (request: Request) => { if (committed && isRead(request)) afterCommit.add(request); };
      const answered = async (response: Response) => {
        const request = response.request();
        const minimum: string | null = request.postDataJSON()?.minimum ?? null;
        if (!afterCommit.has(request) || minimum === null || !response.ok()) return;
        const text = await response.text().catch(() => null);
        if (text !== null) seen.push({ minimum, text });
      };
      page.on("request", sent);
      page.on("response", answered);
      return { seen, stop: () => { page.off("request", sent); page.off("response", answered); } };
    });
    try {
      registerMaterial(online.directory, online.topic, online.handles.registrant, { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members" });
      committed = true;
      for (const { page } of watchers) await expect.poll(() => notified(page, online.topic, "material"), cliLive).toBe(1);
      for (const [index, { page }] of watchers.entries()) {
        const frames = (await events(page)).filter(entry => entry.notification.topic_id === online.topic);
        expect(frames.filter(entry => entry.notification.kind === "material")).toHaveLength(1);
        expect(frames.map(entry => entry.notification.kind).filter(kind => kind !== "material" && kind !== "topic")).toEqual([]);
        const { seen } = reads[index];
        const fenceRead = () => seen.find(entry => JSON.parse(entry.text).status === "ready");
        await expect.poll(() => fenceRead() !== undefined, cliLive).toBe(true);
        const read = fenceRead()!;
        const list: AttentionListRead = JSON.parse(read.text).value;
        expect(list.items.map(item => item.item_key).sort()).toEqual(before[index]);
        expect(connectorItemsOf(list)).toEqual([]);
        for (const secret of secrets) expect(read.text.includes(secret)).toBe(false);
      }
    } finally {
      for (const { stop } of reads) stop();
    }
    for (const { page } of watchers) {
      await expect(attentionItems(page).filter({ has: page.getByRole("link", { name: connectorLinkLabel, exact: true }) })).toHaveCount(0);
      await noLeaks(page, secrets);
    }
  };
}

/** The Markdown fixture with a unique line, so its stored copy can be traced; `etag` names its version. */
function copyOf(marker: string, etag: string): { document: FakeDocument; text: string; marker: string } {
  const line = `Attention marker ${marker}`;
  const document: FakeDocument = { ...tracerDocument, body: `${tracerDocument.body}${line}\r\n`, etag };
  return { document, text: normalize(document.body!), marker: line };
}

/** Serves `document` at a path of its own (removed when the test closes) and registers it as the registrant's online material. */
async function registerWeb(online: Online, name: string, document: FakeDocument): Promise<Served> {
  const { registrant, unique } = online;
  const path = `/docs/attention-${name}-${unique}.md`;
  const address = `${docsOrigin}${path}`;
  const title = `Attention ${name} ${unique}`;
  online.paths.push(path);
  await fakeDocument(path, document);
  const previewed = await onlinePreview(registrant, { source: docsSource, address, title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await onlineRegister(registrant, "Register online material");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  await onlineRegistered(registrant, receipt);
  return { id: receipt.material_id, record: registrant.locator(`#${recordAnchor("material", receipt.material_id)}`), title, path, address };
}

/** Registers an online document whose source answers 503 as unconfirmed: the import could not fetch it. */
async function registerUnconfirmed(online: Online, name: string): Promise<Served> {
  const { registrant, unique } = online;
  const path = `/docs/attention-${name}-${unique}.md`;
  const address = `${docsOrigin}${path}`;
  const title = `Attention ${name} ${unique}`;
  online.paths.push(path);
  await fakeDocument(path, { status: 503, content_type: "text/plain; charset=utf-8", body: `Outage ${unique}` });
  const previewed = await onlinePreview(registrant, { source: docsSource, address, title });
  expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "unconfirmed" });
  const registered = await onlineRegister(registrant, "Register as unconfirmed");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  return { id: receipt.material_id, record: registrant.locator(`#${recordAnchor("material", receipt.material_id)}`), title, path, address };
}

/**
 * Shares the stored copy of `record` with the recipient alone, after the copy confirmation the preview asks for. Live Material and Topic notifications
 * of these tests re-read the preview while it is open, so it is the applied read being one of the reads of exactly that recipient set that is waited
 * for, not the first response of it.
 */
async function shareCopy(online: Online, record: Locator): Promise<void> {
  const { registrant, handles } = online;
  const preview = await openMaterialShare(registrant, record);
  const forRecipient = new Set<string>();
  const remember = async (response: Response) => {
    if (response.request().method() !== "POST" || !response.url().includes("preview_sharing_reflected") || !response.ok()) return;
    const body = await response.json().catch(() => null) as { status?: string; cursor: string; value: { recipients: { handle: string }[] } } | null;
    if (body?.status === "ready" && body.value.recipients.length === 1 && body.value.recipients[0].handle === handles.recipient) forRecipient.add(body.cursor);
  };
  registrant.on("response", remember);
  try {
    await expect(permissionPanel(preview)).toBeVisible();
    await preview.getByRole("checkbox", { name: handles.bystander, exact: true }).setChecked(false);
    await preview.getByRole("checkbox", { name: handles.recipient, exact: true }).setChecked(true);
    await expect.poll(async () => forRecipient.has((await preview.getAttribute("data-reflected-cursor")) ?? ""), cliLive).toBe(true);
  } finally {
    registrant.off("response", remember);
  }
  await copyConfirmation(preview).check();
  await confirmMaterialShare(registrant);
}

/** Registers a private Slack thread of a channel of the test's own as the registrant's conversation material. */
async function registerThread(online: Online): Promise<Registered & { channel: string; name: string; edit: (text: string) => Promise<void> }> {
  const { registrant, topic, ownerId, tag, unique } = online;
  const upper = tag.toUpperCase();
  const [channel, mina, joon] = [`C0${upper}T`, `U0${upper}1`, `U0${upper}2`];
  const name = `attention-${tag}`;
  const title = `Attention thread ${unique}`;
  await fakeSlackUser(mina, { name: `mina${tag}`, display_name: `Mina ${tag}` });
  await fakeSlackUser(joon, { name: `joon${tag}`, display_name: `Joon ${tag}` });
  await fakeSlackChannel(channel, { name, kind: "private" });
  await fakeSlackMessage(channel, root, { user: mina, text: `Which option do we take? ${tag}` });
  await fakeSlackMessage(channel, reply, { user: joon, thread_ts: root, text: `Option A ${tag}` });
  expect(grantChannelScope(topic, ownerId, "fake-slack", channel)).toBe(granted);
  const link = `${workspace}/archives/${channel}/p${root.replace(".", "")}`;
  const previewed = await slackPreview(registrant, { source: slackSource, channel, thread: link, title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await slackRegister(registrant, "Register conversation");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  await slackRegistered(registrant, receipt);
  return {
    id: receipt.material_id, record: registrant.locator(`#${recordAnchor("material", receipt.material_id)}`), title, channel, name,
    edit: text => fakeSlackMessage(channel, reply, { user: joon, thread_ts: root, text, edited: true }),
  };
}

const branchOf = (unique: string) => `e2e-${unique}`;
const pathIn = (unique: string, name: string) => `docs/e2e-${unique}/${name}`;
const crlf = (...lines: string[]) => `${lines.join("\r\n")}\r\n`;

/** Commits `files` (path to raw content) to the test's own branch; the first commit starts the branch from `main`. */
function commitFiles(unique: string, files: Record<string, string>, first = false): Promise<string> {
  return fakeGitCommit(handbook, {
    branch: branchOf(unique), ...(first ? { from: "main" } : {}),
    files: Object.fromEntries(Object.entries(files).map(([path, content]) => [path, { content }])),
  });
}

/** A commit with no parent on a branch of its own, which a force push can then make the tracked branch's head. */
function orphanCommit(unique: string, name: string, files: Record<string, string>): Promise<string> {
  return fakeGitCommit(handbook, {
    branch: `orphan-${name}-${unique}`, files: Object.fromEntries(Object.entries(files).map(([path, content]) => [path, { content }])),
  });
}

/** Previews and registers `path` of the test's own branch as the registrant's tracked Git document. */
async function registerGit(online: Online, path: string, title: string): Promise<Registered> {
  const { registrant, unique } = online;
  const previewed = await gitPreview(registrant, { source: gitSource, repository: handbook, path, kind: "Branch", reference: branchOf(unique), title });
  expect(previewed.response.ok(), previewed.text).toBe(true);
  const registered = await gitRegister(registrant, "Register Git document");
  expect(registered.response.ok(), registered.text).toBe(true);
  const receipt: { material_id: string } = JSON.parse(registered.text);
  await gitRegistered(registrant, receipt);
  return { id: receipt.material_id, record: registrant.locator(`#${recordAnchor("material", receipt.material_id)}`), title };
}

/** Opens the material, so the newer text is on the screen, and adopts the newer version. */
async function adopt(record: Locator, title: string): Promise<void> {
  await materialAction(record, "Open material", { title }).click();
  await newerVersionText(record);
  const adopted = await adoptNewer(record);
  expect(adopted.response.ok(), adopted.text).toBe(true);
}

test("a changed online document the registrant refreshed is a newer-version item on the home and topic lists for the registrant alone, whose link opens the material's record, while a failed refresh and a channel that changed boundary leave nothing, a read mark outlives a repeated refresh, and adopting the version ends the item", async ({ browser }) => {
  test.setTimeout(420_000);
  const online = await open(browser, "newer", { slack: true });
  try {
    const { ownerList, ownerHome, topic, unique, ownerSide } = online;
    const first = copyOf(`${unique}-one`, tracerDocument.etag!);
    const second = copyOf(`${unique}-two`, `"newer-${unique}"`);
    const doc = await registerWeb(online, "newer", first.document);
    const thread = await registerThread(online);
    const secrets = [
      doc.title, doc.address, doc.path, first.marker, second.marker, `newer-${unique}`, sha256(first.text), sha256(second.text), thread.title, thread.channel, thread.name,
      unreachableReason, "fake-docs", "fake-slack",
    ];
    const [owned, received, bystood] = await Promise.all([loadSide(online, ownerSide), loadSide(online, online.recipientSide.slice(0, 1)), loadSide(online, online.bystanderSide.slice(0, 1))]);
    for (const list of [...owned, ...received, ...bystood]) expect(connectorItemsOf(list)).toEqual([]);

    // A source that cannot answer and a channel that changed between public and private record nothing, so no list has anything to show.
    await fakeDocument(doc.path, { status: 503, content_type: "text/plain; charset=utf-8", body: "busy" });
    const busy = await refreshOnline(doc.record);
    expect(busy.response.ok(), busy.text).toBe(true);
    expect(JSON.parse(busy.text)).toMatchObject({ outcome: "unchanged", newer: false, version: 1, cursor: null });
    await fakeSlackPatch(thread.channel, { kind: "public" });
    const turned = await refreshOnline(thread.record);
    expect(turned.response.ok(), turned.text).toBe(true);
    expect(JSON.parse(turned.text)).toMatchObject({ outcome: "boundary_changed", cursor: null });
    for (const list of await loadSide(online, ownerSide)) expect(connectorItemsOf(list)).toEqual([]);

    // The source changed and the registrant refreshes: the item appears on both lists without a reload.
    const newerGuard = await watch(online, [online.recipientSide[0], online.bystanderSide[0]]);
    const sentences = connectorSentences.newer(1);
    await fakeDocument(doc.path, second.document);
    const shown = appears(ownerSide, doc.id, sentences.reason);
    const found = await refreshOnline(doc.record);
    expect(found.response.ok(), found.text).toBe(true);
    expect(JSON.parse(found.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1 });
    const [onTopic, onHome] = await shown;
    const item = connectorItemOf(onTopic.list, doc.id)!;
    expect(item).toEqual({
      item_key: expect.stringMatching(/^[0-9a-f]{64}$/), category: "changes_affecting_me", importance: "normal", topic_id: topic, topic_title: online.title, ...sentences,
      links: [{ label: connectorLinkLabel, anchor: `material-${doc.id}` }], since_micros: expect.any(Number), read: false, announce: expect.any(Boolean),
    });
    expect(connectorItemsOf(onTopic.list)).toEqual([item]);
    expect(connectorItemOf(onHome.list, doc.id)?.item_key).toBe(item.item_key);
    expectCarriesNothing(onTopic, doc.id, secrets);
    expectCarriesNothing(onHome, doc.id, secrets);
    for (const side of ownerSide) await expectItem(online, side, doc.id, sentences);

    // The other members, one of them not shared the material, see nothing of it, on screen or in a read.
    await newerGuard("newer", secrets);

    // A read mark belongs to the observation: refreshing again finds the same newer version, and the item keeps its key and stays read.
    await markRead(ownerList, topic, item.item_key);
    const again = await refreshOnline(doc.record);
    expect(JSON.parse(again.text)).toMatchObject({ outcome: "still_newer", newer: true, version: 1, cursor: null });
    for (const list of await loadSide(online, ownerSide)) expect(connectorItemOf(list, doc.id)).toMatchObject({ item_key: item.item_key, read: true });
    for (const side of ownerSide) await expectItem(online, side, doc.id, sentences, { read: true });

    // Each list's link goes to the material's record in the evidence area.
    await followConnectorLink(ownerList, connectorItem(ownerList, doc.id), topic, doc.id);
    await followConnectorLink(ownerHome, connectorItem(ownerHome, doc.id), topic, doc.id);

    // Adopting the version ends the item on both lists, and nothing of the thread's eventless outcome is left behind.
    await loadSide(online, ownerSide);
    for (const { page } of ownerSide) await expect(connectorItem(page, doc.id)).toBeVisible();
    await adopt(doc.record, doc.title);
    for (const { page } of ownerSide) await expect(connectorItem(page, doc.id)).toHaveCount(0, cliLive);
    for (const list of await loadSide(online, ownerSide)) expect(connectorItemsOf(list)).toEqual([]);
  } finally { await online.close(); }
});

test("a refused document is an access-loss item for its registrant and for the member the copy is shared with, each in their own words and for no other member, recovery ends both, a scope revoke replaces the loss item for the same two, and stopping the share ends the recipient's", async ({ browser }) => {
  test.setTimeout(420_000);
  const online = await open(browser, "loss");
  try {
    const { registrant, topic, unique, handles, ownerId, ownerSide, recipientSide, bystanderSide } = online;
    const copy = copyOf(`${unique}-kept`, tracerDocument.etag!);
    const doc = await registerWeb(online, "loss", copy.document);
    const secrets = [doc.title, doc.address, doc.path, copy.marker, sha256(copy.text), "The source denied access or no longer has this document.", "fake-docs"];
    await shareCopy(online, doc.record);
    const [owned, received, bystood] = await Promise.all([loadSide(online, ownerSide), loadSide(online, recipientSide), loadSide(online, bystanderSide)]);
    for (const list of [...owned, ...received, ...bystood]) expect(connectorItemsOf(list)).toEqual([]);

    // The refresh is refused: both members get an item in their own sentences, on both of their lists and without a reload.
    const lose = async (): Promise<string> => {
      const mine = connectorSentences.accessLost("registrant", 1);
      const theirs = connectorSentences.accessLost("recipient", 1);
      await fakeDocument(doc.path, { status: 403, content_type: "text/plain; charset=utf-8", body: "denied" });
      const shown = [appears(ownerSide, doc.id, mine.reason), appears(recipientSide, doc.id, theirs.reason)];
      const refused = await refreshOnline(doc.record);
      expect(refused.response.ok(), refused.text).toBe(true);
      expect(JSON.parse(refused.text)).toMatchObject({ outcome: "access_lost", newer: false, version: 1 });
      const [ownerReads, recipientReads] = await Promise.all(shown);
      for (const read of [...ownerReads, ...recipientReads]) {
        expect(connectorItemsOf(read.list)).toHaveLength(1);
        expectCarriesNothing(read, doc.id, secrets);
      }
      for (const read of [ownerReads[0], recipientReads[0]]) {
        expect(connectorItemOf(read.list, doc.id)).toMatchObject({
          category: "changes_affecting_me", importance: "normal", topic_id: topic, links: [{ label: connectorLinkLabel, anchor: `material-${doc.id}` }], read: false,
        });
      }
      for (const side of ownerSide) await expectItem(online, side, doc.id, mine);
      for (const side of recipientSide) await expectItem(online, side, doc.id, theirs);
      return connectorItemOf(ownerReads[0].list, doc.id)!.item_key;
    };
    const lostGuard = await watch(online, bystanderSide);
    const firstKey = await lose();
    await lostGuard("lost", secrets);

    // The source answers again: the registrant's refresh records the recovery and both items end.
    await fakeDocument(doc.path, copy.document);
    const restored = await refreshOnline(doc.record);
    expect(restored.response.ok(), restored.text).toBe(true);
    expect(JSON.parse(restored.text)).toMatchObject({ outcome: "access_restored", newer: false, version: 1, reason: null });
    for (const { page } of [...ownerSide, ...recipientSide]) await expect(connectorItem(page, doc.id)).toHaveCount(0, cliLive);

    // A second refusal is a new loss with a new item; the scope revoke then replaces it for the registrant and the recipient alike.
    const revokedGuard = await watch(online, bystanderSide);
    expect(await lose()).not.toBe(firstKey);
    const revokedMine = connectorSentences.scopeRevoked("registrant");
    const revokedTheirs = connectorSentences.scopeRevoked("recipient");
    const shown = [appears(ownerSide, doc.id, revokedMine.reason), appears(recipientSide, doc.id, revokedTheirs.reason)];
    expect(revokeScope(topic, ownerId, "fake-docs", docsOrigin)).toBe(revoked);
    for (const read of (await Promise.all(shown)).flat()) {
      expect(connectorItemsOf(read.list)).toHaveLength(1);
      expectCarriesNothing(read, doc.id, secrets);
    }
    for (const side of ownerSide) await expectItem(online, side, doc.id, revokedMine);
    for (const side of recipientSide) await expectItem(online, side, doc.id, revokedTheirs);
    await revokedGuard("revoked", secrets);

    // Stopping the share takes the item from the recipient at once; the registrant's stays.
    await stopSharingTo(registrant, tracerDocument.body!.split("\r\n")[0], handles.recipient);
    for (const { page } of recipientSide) await expect(connectorItem(page, doc.id)).toHaveCount(0, cliLive);
    for (const side of ownerSide) await expectItem(online, side, doc.id, revokedMine);
    for (const list of await loadSide(online, recipientSide)) expect(connectorItemsOf(list)).toEqual([]);
  } finally { await online.close(); }
});

test("a Git document whose reviewed commit left the branch is an item for its registrant alone, its changed-text case is one newer-version item with the unavailable sentence, an unconfirmed import is an item until Import again succeeds, and a Slack thread edit is a newer-version item", async ({ browser }) => {
  test.setTimeout(480_000);
  const online = await open(browser, "kinds", { git: true, slack: true });
  try {
    const { unique, tag, topic, ownerId, handles, registrant, ownerList, ownerSide, recipientSide, bystanderSide } = online;
    const branch = branchOf(unique);
    const path = pathIn(unique, "plan.md");
    const raw1 = crlf(`# Git notes ${unique}`, "", `Original marker ${unique}`);
    const raw2 = crlf(`# Git notes ${unique}`, "", `Rewritten marker ${unique}`);
    const sha1 = await commitFiles(unique, { [path]: raw1 }, true);
    const git = await registerGit(online, path, `Attention plan ${unique}`);
    const thread = await registerThread(online);
    const secrets = [
      git.title, path, branch, handbook, sha1, `Original marker ${unique}`, `Rewritten marker ${unique}`, thread.title, thread.channel, thread.name, `Option B ${tag}`,
      unreachableReason, "fake-git", "fake-slack", "fake-docs",
    ];
    await shareCopy(online, git.record);
    const others = [recipientSide[0], bystanderSide[0]];
    const [owned, received, bystood] = await Promise.all([loadSide(online, ownerSide), loadSide(online, recipientSide.slice(0, 1)), loadSide(online, bystanderSide.slice(0, 1))]);
    for (const list of [...owned, ...received, ...bystood]) expect(connectorItemsOf(list)).toEqual([]);
    // The Git copy is shared with the recipient and the bystander is the control: every item below is the registrant's alone for both of them.
    const unconfirmedGuard = await watch(online, others);

    // A reply of the thread is edited at the source: the registrant's refresh makes it a newer version, and that is an item.
    const newer = connectorSentences.newer(1);
    await thread.edit(`Option B ${tag}`);
    let shown = appears(ownerSide, thread.id, newer.reason);
    const edited = await refreshOnline(thread.record);
    expect(edited.response.ok(), edited.text).toBe(true);
    expect(JSON.parse(edited.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1 });
    for (const read of await shown) expectCarriesNothing(read, thread.id, secrets);
    for (const side of ownerSide) await expectItem(online, side, thread.id, newer);

    // An import whose source could not be fetched is recorded as unconfirmed; that is an item until an import succeeds.
    const unconfirmed = connectorSentences.unconfirmed();
    const shownUnconfirmed = Promise.all(ownerSide.map(({ page, scope }) =>
      attentionRead<AttentionListRead>(page, scope, list => connectorItemsOf(list).some(item => item.reason === unconfirmed.reason))));
    const outage = await registerUnconfirmed(online, "unconfirmed");
    const unconfirmedReads = await shownUnconfirmed;
    for (const read of unconfirmedReads) expectCarriesNothing(read, outage.id, [...secrets, outage.title, outage.address, outage.path]);
    for (const side of ownerSide) await expectItem(online, side, outage.id, unconfirmed);
    const unconfirmedKey = connectorItemOf(unconfirmedReads[0].list, outage.id)!.item_key;

    // Importing again while the source is still down changes nothing: the item is the same one.
    const failed = await importAgain(outage.record);
    expect(failed.response.ok(), failed.text).toBe(true);
    expect(JSON.parse(failed.text)).toMatchObject({ outcome: "unconfirmed", version: null, cursor: null });
    for (const list of await loadSide(online, ownerSide)) expect(connectorItemOf(list, outage.id)).toMatchObject({ item_key: unconfirmedKey, read: false });
    await unconfirmedGuard("unconfirmed", secrets);

    // A read mark belongs to the observation: revoking the scope replaces the item, and allowing the same scope again brings the first item back, still read.
    await markRead(ownerList, topic, unconfirmedKey);
    await loadSide(online, ownerSide);
    for (const side of ownerSide) await expectItem(online, side, outage.id, unconfirmed, { read: true });
    const revokedMine = connectorSentences.scopeRevoked("registrant");
    const shownRevoked = appears(ownerSide, outage.id, revokedMine.reason);
    expect(revokeScope(topic, ownerId, "fake-docs", docsOrigin)).toBe(revoked);
    await shownRevoked;
    for (const side of ownerSide) await expectItem(online, side, outage.id, revokedMine);
    for (const { page } of ownerSide) await expect(attentionItems(page).filter({ hasText: unconfirmed.reason })).toHaveCount(0, cliLive);
    const shownBack = Promise.all(ownerSide.map(({ page, scope }) =>
      attentionRead<AttentionListRead>(page, scope, list => connectorItemOf(list, outage.id)?.reason === unconfirmed.reason)));
    expect(grantScope(topic, ownerId, "fake-docs", docsOrigin)).toBe(granted);
    for (const read of await shownBack) expect(connectorItemOf(read.list, outage.id)).toMatchObject({ item_key: unconfirmedKey, read: true });
    for (const side of ownerSide) await expectItem(online, side, outage.id, unconfirmed, { read: true });
    for (const { page } of ownerSide) await expect(attentionItems(page).filter({ hasText: revokedMine.reason })).toHaveCount(0, cliLive);

    // The branch is force-pushed to a commit with no history and the same text: the reviewed commit is gone and that is all that changed.
    const gone = connectorSentences.reviewedUnavailable(1);
    const orphan = await orphanCommit(unique, "same", { [path]: raw1 });
    const goneGuard = await watch(online, others);
    await fakeGitBranch(handbook, branch, orphan);
    shown = appears(ownerSide, git.id, gone.reason);
    const same = await refreshOnline(git.record);
    expect(same.response.ok(), same.text).toBe(true);
    expect(JSON.parse(same.text)).toMatchObject({ outcome: "reviewed_unavailable", newer: false, version: 1 });
    for (const read of await shown) {
      expect(connectorItemsOf(read.list)).toHaveLength(3);
      expectCarriesNothing(read, git.id, secrets);
    }
    for (const side of ownerSide) await expectItem(online, side, git.id, gone);

    // The other members see none of the three kinds: all are the registrant's alone.
    await goneGuard("kinds", secrets);

    // The branch back over the reviewed commit ends that item and no other.
    const mergedGuard = await watch(online, others);
    await fakeGitBranch(handbook, branch, sha1);
    const back = await refreshOnline(git.record);
    expect(JSON.parse(back.text)).toMatchObject({ outcome: "reviewed_available", newer: false });
    for (const { page } of ownerSide) await expect(connectorItem(page, git.id)).toHaveCount(0, cliLive);
    for (const side of ownerSide) {
      await expectItem(online, side, thread.id, newer);
      await expectItem(online, side, outage.id, unconfirmed, { read: true });
    }

    // Force-pushed again, now to other text, with the reviewed commit removed: one item, the newer version's with the unavailable sentence.
    const merged = connectorSentences.newer(1, { reviewedGone: true, shared: true });
    const orphanChanged = await orphanCommit(unique, "changed", { [path]: raw2 });
    await fakeGitBranch(handbook, branch, orphanChanged);
    await fakeGitRemoveCommit(handbook, sha1);
    shown = appears(ownerSide, git.id, merged.reason);
    const both = await refreshOnline(git.record);
    expect(both.response.ok(), both.text).toBe(true);
    expect(JSON.parse(both.text)).toMatchObject({ outcome: "reviewed_unavailable", newer: true, version: 1 });
    for (const read of await shown) {
      expect(connectorItemsOf(read.list)).toHaveLength(3);
      expectCarriesNothing(read, git.id, [...secrets, sha1, orphanChanged]);
    }
    for (const side of ownerSide) await expectItem(online, side, git.id, merged);
    for (const { page } of ownerSide) await expect(attentionItems(page).filter({ hasText: gone.reason })).toHaveCount(0);
    await mergedGuard("merged", secrets);

    // A successful Import again ends the unconfirmed item; adopting the two newer versions ends theirs.
    await fakeDocument(outage.path, copyOf(`${unique}-recovered`, tracerDocument.etag!).document);
    const imported = await importAgain(outage.record);
    expect(imported.response.ok(), imported.text).toBe(true);
    expect(JSON.parse(imported.text)).toMatchObject({ outcome: "imported", version: 2, reason: null });
    for (const { page } of ownerSide) await expect(connectorItem(page, outage.id)).toHaveCount(0, cliLive);
    await stopSharingTo(registrant, `# Git notes ${unique}`, handles.recipient);
    for (const list of await loadSide(online, others)) expect(connectorItemsOf(list)).toEqual([]);
    await adopt(git.record, git.title);
    await adopt(thread.record, thread.title);
    for (const { page } of ownerSide) {
      await expect(connectorItem(page, git.id)).toHaveCount(0, cliLive);
      await expect(connectorItem(page, thread.id)).toHaveCount(0, cliLive);
    }
    for (const list of await loadSide(online, ownerSide)) expect(connectorItemsOf(list)).toEqual([]);
  } finally { await online.close(); }
});
