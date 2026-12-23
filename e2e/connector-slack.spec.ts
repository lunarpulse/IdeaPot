import { createHash, randomBytes, randomUUID } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Response } from "@playwright/test";
import {
  accessLossLines, adoptNewer, adoptedLine, agreementNote, agreementNotice, captureResponses, chooseConversationSource, cliLive, commandId, connectorSecret, containsJsonString,
  conversationChannelChoice, conversationDirectRefused, conversationFailure, conversationNotAllowed, conversationRecordSource, conversationUnknown, decisionPanel, escape, events,
  fakeSlackChannel, fakeSlackDelete, fakeSlackMessage, fakeSlackPatch, fakeSlackStats, fakeSlackTokens, fakeSlackUser, fakeSlackUserRequests, goToArea, grantChannelScope, kinds,
  live, loseNextResponse, materialAction, newerVersion, newerVersionText, noLeaks, notified, onlineResult, openEvidence, openMembersFixture, probe, readAgainButton, ready, readyResponse,
  recordAnchor,
  refreshButton, refreshOnline, refreshSentences, registerMaterial, reloadWorkbench, responseText, retryRegisteringConversation, routes, run, settledTopicText, shownTopicVersion,
  sharedStancesText, signIn, slackDirect, slackPreview, slackRegister, slackRegistered, slackSecretFile, understanding, withdrawHint, expectUnknownTarget, refusalCode,
} from "./support";
import type { MembersFixture } from "./support";

// The versioned input budget the server enforces (`config/input-budget.json`, mounted at `/config` beside `/e2e` in compose).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
const conversationBudget = budget.conversation as { max_messages: number; max_window_days: number; max_chars: number; max_response_bytes: number; timeout_ms: number; max_requests: number };
for (const [name, value] of Object.entries(conversationBudget)) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json conversation.${name} must be a positive integer`);
}

// The allowed Slack connection (`config/connectors-e2e.json`) as the **Conversation source** option names it, the workspace its permalinks name, and the
// messages' own time (2025-11-10 09:12 UTC); every test creates channels, members and messages of its own through the control API, so reruns and the
// two backend profiles never share a conversation.
const source = "Fake Slack";
const workspace = "https://fake-workspace.slack.test";
const root = "1762765920.000100";
const rootTime = "2025-11-10 09:12 UTC";
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
const stored = "What will be stored: the conversation scope, the source, the collection time, and the text copy below with each speaker's display name, message time and link. Slack member IDs, email addresses, reactions and files are not stored.";
const requestKeys = ["channel", "command_id", "connection", "expectation", "title", "topic_id", "unit"];
const receiptKeys = ["cursor", "material_id"];

type Unit = { kind: "thread"; link: string } | { kind: "window"; from_utc: string; to_utc: string };
type RegisterRequest = {
  topic_id: string; command_id: string; connection: string; channel: string; unit: Unit; title: string; expectation: { kind: "fetched"; sha256: string } | { kind: "unconfirmed" };
};
type Receipt = { material_id: string; cursor: string };
type Slack = {
  fixture: MembersFixture; topic: string; outside: string; ownerId: string; owner: Page; observer: Page; consultant: Page; token: string;
  handles: { owner: string; observer: string; consultant: string };
};

/** An independent oracle: SHA-256 of the stored text's UTF-8 bytes. */
const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");

const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });
/** The probe's notification kinds without the connection's own `resync` frames: what the stream carried about the records. */
const recordKinds = async (page: Page) => (await kinds(page)).filter(kind => kind !== "resync");
/** The read timestamps of the member panels, which differ between two reads of the same records. */
const readAt = /Read at -?\d{4,}-\d{2}-\d{2} \d{2}:\d{2}:\d{2} UTC/g;
/**
 * What the member's position areas show: the understanding check and the shared stances of the understanding area, and the decision panel. A
 * conversation records none of them, so the three read the same before and after it is registered. Returns to the evidence area.
 */
async function positionsOf(page: Page) {
  await goToArea(page, "understanding");
  const alignment = (await settledTopicText(page, understanding(page))).replace(readAt, "Read at [read timestamp]");
  // A collapsed list is hidden text, which `innerText` leaves out.
  const stances = await sharedStancesText(page);
  await goToArea(page, "decision");
  const decision = await settledTopicText(page, decisionPanel(page));
  await goToArea(page, "evidence");
  return { alignment, stances, decision };
}
/**
 * The labels (surface and position, never the value) of the planted `secrets` that `has` finds on a surface: a leak names where it was, and no
 * token or identifier reaches an assertion's title or matcher.
 */
const carried = (surface: string, secrets: string[], has: (secret: string) => boolean) => secrets.flatMap((secret, index) => (has(secret) ? [`${surface} #${index}`] : []));
/** The topic version the decision panel shows (a registrant-only material never moves it), returning to the evidence area. */
async function topicVersionOf(page: Page): Promise<number> {
  await goToArea(page, "decision");
  const version = await shownTopicVersion(decisionPanel(page));
  await goToArea(page, "evidence");
  return version;
}

/**
 * Three accounts made for the test alone (a unique handle suffix, the tracer passwords): the owner (the registrant), an observer (member) on the
 * topic's evidence area, and a consultant who is signed in but no member. Their own fetch budget is the test's own: the per-member connector
 * admission window is never spent from the shared `tracer_owner`, which every other connector spec uses. The Slack connection's bot token is this
 * run's own random one (never committed).
 */
function seedSlackMembers(fixture: MembersFixture, label: string) {
  const { unique, tag, directory } = fixture;
  const handles = { owner: `slack_owner_${tag}`, observer: `slack_observer_${tag}`, consultant: `slack_consultant_${tag}` };
  const key = `${label}-${unique}`;
  const seed = JSON.parse(readFileSync(join(__dirname, "fixtures", "tracer.json"), "utf8"));
  seed.accounts = [
    { handle: handles.owner, password_env: "TRACER_OWNER_PASSWORD" },
    { handle: handles.observer, password_env: "TRACER_OBSERVER_PASSWORD" },
    { handle: handles.consultant, password_env: "TRACER_CONSULTANT_PASSWORD" },
  ];
  seed.topics = [
    {
      key, owner: handles.owner, title: `${label} ${unique}`, purpose: "Record how meanings relate", members: [handles.observer],
      related: [{ handle: handles.owner, reason: `Owns the glossary ${unique}` }],
    },
    {
      key: `${key}-outside`, owner: handles.owner, title: `${label} outside ${unique}`, purpose: "Give the consultant an account outside the topic", members: [handles.consultant],
      related: [{ handle: handles.owner, reason: `Owns the outside topic ${unique}` }],
    },
  ];
  seed.data_processing.approver = handles.owner;
  seed.data_processing.approved_topics = seed.topics.map((topic: { key: string }) => topic.key);
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify(seed));
  const seeded = JSON.parse(run(["seed", "--fixture", path, "--json"]));
  const topic: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === key)?.topic_id;
  const outside: string | undefined = seeded.topics.find((entry: { key: string }) => entry.key === `${key}-outside`)?.topic_id;
  const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles.owner)?.account_id;
  if (!topic || !outside || !ownerId) throw new Error(`Seed CLI omitted topic ${key}, its outside topic or its owner`);
  return { topic, outside, ownerId, handles };
}

async function open(browser: Browser, label: string): Promise<Slack> {
  const members = await openMembersFixture(browser, label);
  try {
    const { topic, outside, ownerId, handles } = seedSlackMembers(members, label);
    const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
    const token = `ideapot-slack-${randomBytes(16).toString("hex")}`;
    connectorSecret(slackSecretFile, token);
    await fakeSlackTokens([token]);
    for (const [index, handle] of [handles.owner, handles.observer, handles.consultant].entries()) {
      const password = passwords[index];
      if (!password) throw new Error(`Set the tracer password for ${handle}`);
      await signIn(members.pages[index], handle, password);
    }
    const [owner, observer, consultant] = members.pages;
    for (const page of [owner, observer]) await openEvidence(page, topic);
    return { fixture: members, topic, outside, ownerId, owner, observer, consultant, token, handles };
  } catch (error) {
    await members.close();
    throw error;
  }
}

/** A material the owner registers through the CLI for Topic members: a live update that is no conversation. */
const fence = ({ fixture, topic, handles }: Slack, title: string) =>
  registerMaterial(fixture.directory, topic, handles.owner, { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members" });

/**
 * The ids this test's own workspace objects have: channels and members are named by the test's unique tag (the fake keeps every run's objects, and
 * both backends may run at once), as Slack writes them (`C…`/`G…` channels, `U…` members, upper case).
 */
function names(tag: string) {
  const upper = tag.toUpperCase();
  return {
    channel: (suffix: string) => `C0${upper}${suffix}`,
    group: (suffix: string) => `G0${upper}${suffix}`,
    user: (suffix: string) => `U0${upper}${suffix}`,
    direct: (suffix: string) => `D0${upper}${suffix}`,
  };
}

/** The permalink of the message at `ts` as the stored text writes it; a reply names its thread. */
const permalink = (channel: string, ts: string, thread?: string) =>
  `${workspace}/archives/${channel}/p${ts.replace(".", "")}${thread ? `?thread_ts=${thread}&cid=${channel}` : ""}`;

test("a member previews an allowed private thread and registers it for themselves only, with its speakers, UTC times, links, boundary and counts, and what agrees in it or reacts to it becomes nothing in the topic and no Slack identifier reaches any screen", async ({ browser }) => {
  test.setTimeout(300_000);
  const slack = await open(browser, "slack-own");
  try {
    const { owner, observer, consultant, topic, ownerId, token } = slack;
    const { unique, tag, directory } = slack.fixture;
    const ids = names(tag);
    const [channel, mina, joon, seo] = [ids.channel("P"), ids.user("1"), ids.user("2"), ids.user("3")];
    const name = `plans-${tag}`;
    const title = `Plans thread ${unique}`;
    const people = {
      mina: { display: `Mina ${tag}`, email: `mina.${tag}@leak.test` },
      joon: { real: `Joon Park ${tag}`, email: `joon.${tag}@leak.test` },
      seo: { name: `seo${tag}`, email: `seo.${tag}@leak.test` },
    };
    const reactions = [`plusone${tag}`, `eyes${tag}`];
    await fakeSlackUser(mina, { name: `mina${tag}`, display_name: people.mina.display, real_name: `Mina Kim ${tag}`, email: people.mina.email });
    await fakeSlackUser(joon, { name: `joon${tag}`, display_name: "", real_name: people.joon.real, email: people.joon.email });
    await fakeSlackUser(seo, { name: people.seo.name, email: people.seo.email });
    await fakeSlackChannel(channel, { name, kind: "private" });
    const replies = ["1762766040.000200", "1762766100.000300", "1762766160.000400"];
    await fakeSlackMessage(channel, root, { user: mina, text: `Shall we go with option A? <@${joon}> please check &amp; confirm`, files: 1, reactions });
    await fakeSlackMessage(channel, replies[0], { user: joon, thread_ts: root, text: "I agree :+1:", edited: true, reactions: [reactions[0]] });
    await fakeSlackMessage(channel, replies[1], { user: seo, thread_ts: root, text: "LGTM :+1:" });
    await fakeSlackMessage(channel, replies[2], { user: mina, thread_ts: root, text: "동의합니다" });
    grantChannelScope(topic, ownerId, "fake-slack", channel);

    // The text the server must store, written by hand from what this test put in the fake: names (display, real, user name), UTC minutes,
    // links, the notation resolved, a file line, nothing about a reaction.
    const expected = [
      `Slack conversation in #${name}\nThread started ${rootTime}`,
      `> Mina ${tag} · ${rootTime} · ${permalink(channel, root)}\n> Shall we go with option A? @${people.joon.real} please check & confirm\n> (1 file is not included.)`,
      `> ${people.joon.real} · 2025-11-10 09:14 UTC · edited · ${permalink(channel, replies[0], root)}\n> I agree :+1:`,
      `> ${people.seo.name} · 2025-11-10 09:15 UTC · ${permalink(channel, replies[1], root)}\n> LGTM :+1:`,
      `> Mina ${tag} · 2025-11-10 09:16 UTC · ${permalink(channel, replies[2], root)}\n> 동의합니다`,
    ].join("\n\n");
    const digest = sha256(expected);
    const link = permalink(channel, root);

    // What a member can see of the other areas before: the stance, understanding check and decision panels, and the stream's positions.
    const positionsBefore = await positionsOf(owner);
    await probe(owner);
    await probe(observer);
    const collected = captureResponses(owner);
    const usersBefore = await fakeSlackUserRequests();

    // The preview reads the channel and the thread once each (and each speaker's name once); nothing is recorded.
    const previewed = await slackPreview(owner, { source, channel, thread: link, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(previewed.payload.request).toEqual({ topic_id: topic, connection: "fake-slack", channel, unit: { kind: "thread", link } });
    const value = JSON.parse(previewed.text);
    expect(value).toMatchObject({
      outcome: "fetched", source, channel_name: name, boundary: "Private channel", scope_label: `Thread started ${rootTime}`, messages: 4, speakers: 3,
      first_at_micros: 1_762_765_920_000_100, last_at_micros: 1_762_766_160_000_400, sha256: digest, chars: Array.from(expected).length, body: expected,
    });
    expect(await fakeSlackStats(channel)).toEqual({ info: 1, replies: 1, history: 0 });
    // The fake counts member lookups for the whole workspace and both backends may be reading it, so only a lower bound is this test's own: at
    // least one lookup for each of the speakers it seeded.
    expect((await fakeSlackUserRequests()) - usersBefore).toBeGreaterThanOrEqual([mina, joon, seo].length);
    const { preview } = previewed;
    await expect(preview.getByRole("heading", { name: "Preview", exact: true })).toBeVisible();
    for (const line of [
      `Source: ${source}`, `Channel: #${name}`, "Source boundary: Private channel", `Conversation scope: Thread started ${rootTime}`, "Version: content digest", `SHA-256: ${digest}`, stored,
      agreementNotice, agreementNote,
    ]) await expect(preview.getByText(line, { exact: true })).toBeVisible();
    await expect(preview.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    await expect(preview.getByText(new RegExp(`^4 messages from 3 speakers, ${utc} – ${utc}$`))).toBeVisible();
    expect(await preview.locator("pre").textContent()).toBe(expected);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(0);

    // Registering reads again, compares the digest the member saw and records the material for its registrant only.
    const registered = await slackRegister<RegisterRequest>(owner, "Register conversation");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(Object.keys(registered.payload.request).sort()).toEqual(requestKeys);
    expect(registered.payload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-slack", channel, unit: { kind: "thread", link }, title, expectation: { kind: "fetched", sha256: digest },
    });
    const receipt = JSON.parse(registered.text) as Receipt;
    expect(Object.keys(receipt).sort()).toEqual(receiptKeys);
    expect(await fakeSlackStats(channel), "one read at the preview and one at the registration").toEqual({ info: 2, replies: 2, history: 0 });
    await slackRegistered(owner, receipt);

    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(record.getByText(new RegExp(`^${slack.handles.owner} · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Slack conversation", { exact: true })).toBeVisible();
    const block = conversationRecordSource(record);
    for (const line of [
      `Source: ${source}`, "Source boundary: Private channel", `Conversation scope: Thread started ${rootTime}`, "4 messages from 3 speakers", "Version kind: content digest",
      agreementNotice, agreementNote,
    ]) await expect(block.getByText(line, { exact: true })).toBeVisible();
    await expect(block.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    await expect(block.getByText(/^Unconfirmed: /)).toHaveCount(0);
    const storedDigest = block.getByText(/^Stored copy SHA-256: [0-9a-f]+…$/);
    expect(digest.startsWith((await storedDigest.innerText()).match(/^Stored copy SHA-256: ([0-9a-f]+)…$/)![1])).toBe(true);
    await expect(block.locator(`[title="${digest}"]`)).toHaveCount(1);
    // The permalink is text a member reads, never a link the page offers.
    await expect(record.getByText(`Original location: ${link}`, { exact: true })).toBeVisible();
    await expect(record.getByRole("link", { name: new RegExp(escape(workspace)) })).toHaveCount(0);
    await materialAction(record, "Open material", { title }).click();
    expect(await record.locator("pre").filter({ hasText: "Shall we go with option A?" }).textContent()).toBe(expected);

    // Nothing but the material was recorded: the stream carried one material notification and no claim, understanding, agreement or topic one,
    // and the decision panel reads as it did, though the thread says "I agree", "LGTM", "동의합니다" and carries reactions.
    await expect.poll(() => recordKinds(owner), cliLive).toEqual(["material"]);
    expect(await positionsOf(owner)).toEqual(positionsBefore);

    // Positive fence: the owner's later Topic members material reaches the observer's stream and S-02; the conversation did not.
    const fenceTitle = `Slack fence ${unique}`;
    fence(slack, fenceTitle);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const identifiers = [mina, joon, seo, people.mina.email, people.joon.email, people.seo.email, ...reactions, token];
    const contentSecrets = [title, channel, link, digest, "Shall we go with option A?", "LGTM", "동의합니다", `Mina ${tag}`, people.joon.real, people.seo.name];
    const planted = [...identifiers, ...contentSecrets];
    const observerStream = await events(observer);
    expect(carried("observer stream", planted, secret => containsJsonString(observerStream, secret))).toEqual([]);
    const [observerRead] = await Promise.all([
      readyResponse<unknown>(
        observer, response => response.request().method() === "POST" && response.url().includes("read_topic_workbench_reflected") && response.request().postDataJSON()?.topic_id === topic,
        text => JSON.stringify(text).includes(fenceTitle),
      ),
      readAgainButton(observer).click(),
    ]);
    expect(observerRead.text).toContain(fenceTitle);
    expect(carried("observer read", planted, secret => observerRead.text.includes(secret))).toEqual([]);
    await ready(observer);
    await noLeaks(observer, [...identifiers, ...contentSecrets]);

    // The registrant's own screen holds the conversation but no member id, address, reaction or token, in the page, its stream or any answer.
    await noLeaks(owner, identifiers);
    const ownerStream = await events(owner);
    expect(carried("owner stream", identifiers, secret => containsJsonString(ownerStream, secret))).toEqual([]);
    // The answers the page received hold the conversation itself, so a leak check over them is not an empty one.
    const ownerBodies = await collected.settled();
    expect(ownerBodies.some(body => body.includes(`Slack conversation in #${name}`)), "the captured answers carry the conversation").toBe(true);
    for (const [index, body] of ownerBodies.entries()) expect(carried(`owner answer ${index}`, identifiers, secret => body.includes(secret))).toEqual([]);

    // A nonmember reads no topic at all: the read is denied as `not found`, and no answer and no page carries the conversation or the fence.
    const topicRead = responseText(consultant, response => response.request().method() === "POST" && response.url().includes("/api/") && response.request().postDataJSON()?.topic_id === topic);
    topicRead.catch(() => {});
    const answers: Promise<string | null>[] = [];
    const collect = (response: Response) => {
      const url = response.url();
      if (url.includes("/api/") && !url.includes("/api/events")) answers.push(response.text().catch(() => null));
    };
    consultant.on("response", collect);
    await consultant.goto(routes.evidence(topic));
    await expect(consultant.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    consultant.off("response", collect);
    const denial = await topicRead;
    expect(denial.response.ok(), denial.text).toBe(false);
    expectUnknownTarget(denial.text);
    // Every answer the page got was read, and the denial among them is the known one, so the leak check below looks at real answers.
    const denied = await Promise.all(answers);
    expect(denied.length).toBeGreaterThan(0);
    expect(denied.filter(text => text === null), "an unreadable answer is no evidence").toEqual([]);
    expect(denied.some(text => text?.includes("TopicUnavailable")), "the denial is among the answers").toBe(true);
    const deniedSurfaces = [...(denied as string[]).map((text, index) => [`denied answer ${index}`, text] as const), ["denial", denial.text] as const];
    for (const [surface, text] of deniedSurfaces) expect(carried(surface, [...identifiers, ...contentSecrets, fenceTitle], secret => text.includes(secret))).toEqual([]);
    await noLeaks(consultant, [...identifiers, ...contentSecrets]);
    expect(await fakeSlackStats(channel), "no other member's screen read the channel").toEqual({ info: 2, replies: 2, history: 0 });
  } finally { await slack.fixture.close(); }
});

test("channels and members outside the grants, direct messages, a channel the bot has not joined and a window past the budget are refused with one reason and no write, and a public channel's two-hour window registers with its reply count and system message line", async ({ browser }) => {
  test.setTimeout(300_000);
  const slack = await open(browser, "slack-policy");
  try {
    const { owner, topic, outside, ownerId } = slack;
    const { unique, tag } = slack.fixture;
    const ids = names(tag);
    const [pub, ungranted, elsewhere, direct, groupDirect, parted, mina, joon, seo] = [
      ids.channel("P"), ids.channel("U"), ids.channel("E"), ids.direct("1"), ids.group("M"), ids.channel("X"), ids.user("1"), ids.user("2"), ids.user("3"),
    ];
    const name = `design-${tag}`;
    const title = `Design window ${unique}`;
    await fakeSlackUser(mina, { name: `mina${tag}`, display_name: `Mina ${tag}` });
    await fakeSlackUser(joon, { name: `joon${tag}`, display_name: `Joon ${tag}` });
    await fakeSlackUser(seo, { name: `seo${tag}`, display_name: `Seo ${tag}` });
    await fakeSlackChannel(pub, { name, kind: "public" });
    await fakeSlackMessage(pub, root, { user: mina, text: `Kickoff notes ${tag}` });
    await fakeSlackMessage(pub, "1762766040.000200", { user: joon, thread_ts: root, text: `Reply one ${tag}` });
    await fakeSlackMessage(pub, "1762766460.000500", { user: seo, subtype: "channel_join", text: `<@${seo}> has joined the channel` });
    for (const channel of [ungranted, elsewhere]) {
      await fakeSlackChannel(channel, { name: `other-${tag}`, kind: "public" });
      await fakeSlackMessage(channel, root, { user: mina, text: `Not for this topic ${tag}` });
    }
    await fakeSlackChannel(groupDirect, { name: `mpdm-${tag}`, kind: "mpim" });
    await fakeSlackMessage(groupDirect, root, { user: mina, text: `A group private word ${tag}` });
    await fakeSlackChannel(parted, { name: `parted-${tag}`, kind: "public", bot_member: false });
    await fakeSlackMessage(parted, root, { user: mina, text: `The bot was never invited ${tag}` });
    for (const channel of [pub, groupDirect, parted]) grantChannelScope(topic, ownerId, "fake-slack", channel);
    // Another topic's grant is no grant of this one.
    grantChannelScope(outside, ownerId, "fake-slack", elsewhere);
    await probe(owner);

    // A public channel's two-hour window: the top-level messages only, the reply count where replies were left out, the system message counted.
    const from = "2025-11-10 09:00";
    const to = "2025-11-10 11:00";
    const expected = [
      `Slack conversation in #${name}\nMessages from ${from} UTC to ${to} UTC`,
      `> Mina ${tag} · ${rootTime} · ${permalink(pub, root)}\n> Kickoff notes ${tag}\n> (1 reply in its thread is not included.)`,
      "(1 system message is not included.)",
    ].join("\n\n");
    const windowed = await slackPreview(owner, { source, channel: pub, from, to, title });
    expect(windowed.response.ok(), windowed.text).toBe(true);
    expect(windowed.payload.request).toEqual({ topic_id: topic, connection: "fake-slack", channel: pub, unit: { kind: "window", from_utc: from, to_utc: to } });
    expect(JSON.parse(windowed.text)).toMatchObject({
      outcome: "fetched", channel_name: name, boundary: "Public channel", scope_label: `Messages from ${from} UTC to ${to} UTC`, messages: 1, speakers: 1, sha256: sha256(expected), body: expected,
    });
    expect(await fakeSlackStats(pub), "a window reads the channel's top-level messages only").toEqual({ info: 1, replies: 0, history: 1 });
    await expect(windowed.preview.getByText("Source boundary: Public channel", { exact: true })).toBeVisible();
    await expect(windowed.preview.getByText(new RegExp(`^1 message from 1 speaker, ${utc} – ${utc}$`))).toBeVisible();
    expect(await windowed.preview.locator("pre").textContent()).toBe(expected);

    // Values the form never offers, sent straight to the server function: a channel without a grant, another topic's grant, a direct-message id, a
    // connection that is no Slack one and a value that is no channel are one sentence, and the workspace is never asked.
    const refuse = (connection: string, channel: string) => slackDirect(owner, windowed.request, "preview_conversation", {
      request: { topic_id: topic, connection, channel, unit: { kind: "thread", link: root } },
    });
    const refusals: string[] = [];
    for (const [connection, channel] of [
      ["fake-slack", ungranted], ["fake-slack", elsewhere], ["fake-slack", direct], ["fake-docs", pub], ["unknown-connection", pub], ["fake-slack", "not-a-channel"],
    ]) {
      const refused = await refuse(connection, channel);
      expect(refused.ok, `${connection} ${channel}: ${refused.text}`).toBe(false);
      expect(refusalCode(refused.text)).toEqual("ConversationNotAllowed");
      refusals.push(refused.text);
    }
    expect(new Set(refusals).size, "every refusal reads the same").toBe(1);
    for (const channel of [ungranted, elsewhere, direct]) expect(await fakeSlackStats(channel), channel).toEqual({ info: 0, replies: 0, history: 0 });
    expect(await fakeSlackStats(pub)).toEqual({ info: 1, replies: 0, history: 1 });

    // The form judges what it can before asking: an end that is not after the start and a link to another channel never leave the page.
    let previews = 0;
    owner.on("request", request => { if (request.url().includes("preview_conversation")) previews++; });
    const registration = await chooseConversationSource(owner, source);
    await conversationChannelChoice(registration).selectOption({ label: `Channel ${pub}` });
    await registration.getByRole("radio", { name: "A time window", exact: true }).check();
    await registration.getByRole("textbox", { name: "From (UTC, YYYY-MM-DD HH:MM)", exact: true }).fill(to);
    await registration.getByRole("textbox", { name: "To (UTC, YYYY-MM-DD HH:MM)", exact: true }).fill(from);
    await registration.getByRole("button", { name: "Preview conversation", exact: true }).click();
    await expect(registration.getByText("The time window must end after it starts.", { exact: true })).toBeVisible();
    await registration.getByRole("radio", { name: "One thread", exact: true }).check();
    await registration.getByRole("textbox", { name: "Thread link", exact: true }).fill(`${workspace}/archives/${elsewhere}/p1762765920000100`);
    await registration.getByRole("button", { name: "Preview conversation", exact: true }).click();
    await expect(registration.getByText("The link points to a different channel.", { exact: true })).toBeVisible();
    expect(previews, "neither check sent a request").toBe(0);

    // A window past the budget is refused by the server before any request to the workspace, in the budget's own number of days.
    const longFrom = Date.UTC(2025, 9, 1);
    const minute = (millis: number) => new Date(millis).toISOString().slice(0, 16).replace("T", " ");
    const tooLong = await slackPreview(owner, {
      source, channel: pub, from: minute(longFrom), to: minute(longFrom + (conversationBudget.max_window_days + 1) * 86_400_000), title,
    });
    expect(tooLong.response.ok(), tooLong.text).toBe(false);
    const longSentence = `The time window is too long (${conversationBudget.max_window_days} days at most).`;
    expect(refusalCode(tooLong.text)).toEqual({ ConversationWindowTooLong: { days: conversationBudget.max_window_days } });
    await expect(alerted(owner, longSentence)).toBeVisible();
    expect(await fakeSlackStats(pub), "the refusal read nothing").toEqual({ info: 1, replies: 0, history: 1 });

    // A group direct message is a closed refusal: one request to learn what it is, nothing after, no way to keep it as unconfirmed.
    const group = await slackPreview(owner, { source, channel: groupDirect, thread: root });
    expect(group.response.ok(), group.text).toBe(true);
    expect(JSON.parse(group.text)).toMatchObject({ outcome: "unconfirmed", reason: "The conversation is a direct message" });
    await expect(group.preview.getByText("Could not fetch: The conversation is a direct message.", { exact: true })).toBeVisible();
    await expect(group.preview.getByText(conversationDirectRefused, { exact: true })).toBeVisible();
    for (const button of ["Register as unconfirmed", "Register conversation"]) await expect(group.preview.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    expect(await fakeSlackStats(groupDirect)).toEqual({ info: 1, replies: 0, history: 0 });
    const forged = await slackDirect(owner, group.request, "register_conversation", {
      request: {
        topic_id: topic, command_id: randomUUID(), connection: "fake-slack", channel: groupDirect, unit: { kind: "thread", link: root }, title: `Forged ${unique}`,
        expectation: { kind: "unconfirmed" },
      },
    });
    expect(forged.ok, forged.text).toBe(false);
    expect(refusalCode(forged.text)).toEqual("ConversationDirectRefused");

    // A public channel the bot has not joined is not read: the workspace denies it.
    const denied = await slackPreview(owner, { source, channel: parted, thread: root });
    expect(denied.response.ok(), denied.text).toBe(true);
    expect(JSON.parse(denied.text)).toMatchObject({ outcome: "unconfirmed", reason: "The source denied access" });
    await expect(denied.preview.getByText("Could not fetch: The source denied access.", { exact: true })).toBeVisible();
    await expect(denied.preview.getByRole("button", { name: "Register as unconfirmed", exact: true })).toBeVisible();
    await expect(denied.preview.getByText(agreementNotice, { exact: true })).toBeVisible();
    expect(await fakeSlackStats(parted)).toEqual({ info: 1, replies: 0, history: 0 });

    // None of the refusals recorded anything; the window registers when asked for with what the member saw.
    expect(await notified(owner, topic, "material")).toBe(0);
    await slackPreview(owner, { source, channel: pub, from, to, title });
    const registered = await slackRegister<RegisterRequest>(owner, "Register conversation");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(registered.payload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-slack", channel: pub, unit: { kind: "window", from_utc: from, to_utc: to }, title,
      expectation: { kind: "fetched", sha256: sha256(expected) },
    });
    const receipt = JSON.parse(registered.text) as Receipt;
    await slackRegistered(owner, receipt);
    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    const block = conversationRecordSource(record);
    for (const line of [
      "Source boundary: Public channel", `Conversation scope: Messages from ${from} UTC to ${to} UTC`, "1 message from 1 speaker", agreementNotice,
    ]) await expect(block.getByText(line, { exact: true })).toBeVisible();
    await expect(record.getByText(`Original location: ${workspace}/archives/${pub}`, { exact: true })).toBeVisible();

    // Fence: a later Topic members material is the only other record of the topic; no refusal recorded anything.
    const fenceTitle = `Policy fence ${unique}`;
    fence(slack, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(2);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(2);
    await noLeaks(owner, [ungranted, elsewhere, `Not for this topic ${tag}`, `A group private word ${tag}`, `The bot was never invited ${tag}`]);
  } finally { await slack.fixture.close(); }
});

test("a changed reply is observed and adopted as a new version without moving the topic, a channel that turns public records nothing, and a first message deleted at the source is an access loss that repeats nothing", async ({ browser }) => {
  test.setTimeout(300_000);
  const slack = await open(browser, "slack-refresh");
  try {
    const { owner, topic, ownerId } = slack;
    const { unique, tag } = slack.fixture;
    const ids = names(tag);
    const [thread, solo, mina, joon] = [ids.channel("T"), ids.channel("S"), ids.user("1"), ids.user("2")];
    const reply = "1762766040.000200";
    await fakeSlackUser(mina, { name: `mina${tag}`, display_name: `Mina ${tag}` });
    await fakeSlackUser(joon, { name: `joon${tag}`, display_name: `Joon ${tag}` });
    await fakeSlackChannel(thread, { name: `refresh-${tag}`, kind: "private" });
    await fakeSlackMessage(thread, root, { user: mina, text: `Which option do we take? ${tag}` });
    await fakeSlackMessage(thread, reply, { user: joon, thread_ts: root, text: `Option A ${tag}` });
    await fakeSlackChannel(solo, { name: `solo-${tag}`, kind: "public" });
    await fakeSlackMessage(solo, root, { user: mina, text: `A thread nobody answered ${tag}` });
    for (const channel of [thread, solo]) grantChannelScope(topic, ownerId, "fake-slack", channel);
    await probe(owner);

    const register = async (channel: string, title: string) => {
      const previewed = await slackPreview(owner, { source, channel, thread: permalink(channel, root), title });
      expect(previewed.response.ok(), previewed.text).toBe(true);
      const registered = await slackRegister(owner, "Register conversation");
      expect(registered.response.ok(), registered.text).toBe(true);
      const receipt = JSON.parse(registered.text) as Receipt;
      await slackRegistered(owner, receipt);
      return { receipt, record: owner.locator(`#${recordAnchor("material", receipt.material_id)}`) };
    };

    const title = `Option thread ${unique}`;
    const { receipt, record } = await register(thread, title);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(1);
    const baseline = await topicVersionOf(owner);
    await expect(refreshButton(record)).toBeVisible();
    await expect(newerVersion(record)).toHaveCount(0);

    // A reply was edited at the source: the refresh reads the same thread again, observes the change and records nothing else.
    const before = await fakeSlackStats(thread);
    await fakeSlackMessage(thread, reply, { user: joon, thread_ts: root, text: `Option B ${tag}`, edited: true });
    const refreshed = await refreshOnline(record);
    expect(refreshed.response.ok(), refreshed.text).toBe(true);
    expect(refreshed.payload.request).toEqual({ topic_id: topic, command_id: expect.any(String), material_id: receipt.material_id, expected_version: 1 });
    expect(JSON.parse(refreshed.text)).toMatchObject({ outcome: "newer_version", newer: true, version: 1, reason: null });
    expect(await fakeSlackStats(thread)).toEqual({ info: before.info + 1, replies: before.replies + 1, history: before.history });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.newer(1));
    await expect(newerVersion(record)).toBeVisible(live);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(2);
    expect(await topicVersionOf(owner)).toBe(baseline);

    // Refreshing again finds the same newer version and records nothing.
    const again = await refreshOnline(record);
    expect(JSON.parse(again.text)).toMatchObject({ outcome: "still_newer", newer: true, version: 1, cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.stillNewer);
    expect(await notified(owner, topic, "material")).toBe(2);

    // The registrant adopts the text the page showed: the newer text is read with the opened material, as written, before the button sends anything.
    await materialAction(record, "Open material", { title }).click();
    expect(await (await newerVersionText(record)).textContent()).toContain(`> Option B ${tag}`);
    // The adoption makes the stored copy a new version; the topic's own version was never involved.
    const adopted = await adoptNewer(record);
    expect(adopted.response.ok(), adopted.text).toBe(true);
    await expect(onlineResult(owner, "adopt")).toHaveText(adoptedLine(2));
    await expect(record.getByText(new RegExp(`^${slack.handles.owner} · Version 2 · `))).toBeVisible(cliLive);
    await expect(newerVersion(record)).toHaveCount(0);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(3);
    expect(await topicVersionOf(owner)).toBe(baseline);

    // The channel turned public at the source: the refresh says so and records nothing; the boundary stays what was recorded until it is registered again.
    await fakeSlackPatch(thread, { kind: "public" });
    const turned = await refreshOnline(record);
    expect(turned.response.ok(), turned.text).toBe(true);
    expect(JSON.parse(turned.text)).toMatchObject({ outcome: "boundary_changed", cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.boundaryChanged);
    await expect(conversationRecordSource(record).getByText("Source boundary: Private channel", { exact: true })).toBeVisible();
    expect(await notified(owner, topic, "material")).toBe(3);

    // A thread whose first message nobody answered is deleted at the source: the workspace no longer has it, which is an access loss, recorded once.
    const second = await register(solo, `Unanswered thread ${unique}`);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(4);
    await fakeSlackDelete(solo, root);
    const lost = await refreshOnline(second.record);
    expect(lost.response.ok(), lost.text).toBe(true);
    expect(JSON.parse(lost.text)).toMatchObject({ outcome: "access_lost" });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.lost);
    await expect(accessLossLines(second.record)).toHaveCount(1, cliLive);
    await expect(withdrawHint(second.record)).toBeVisible();
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(5);
    const repeated = await refreshOnline(second.record);
    expect(JSON.parse(repeated.text)).toMatchObject({ outcome: "still_unavailable", cursor: null });
    await expect(onlineResult(owner, "refresh")).toHaveText(refreshSentences.stillUnavailable);
    await expect(accessLossLines(second.record)).toHaveCount(1);
    expect(await notified(owner, topic, "material")).toBe(5);
  } finally { await slack.fixture.close(); }
});

test("a lost registration response keeps its recovery through live updates, a closed form and Reload, and the retry sends the byte-identical request for one material without reading the workspace again", async ({ browser }) => {
  test.setTimeout(240_000);
  const slack = await open(browser, "slack-lost");
  try {
    const { owner, topic, ownerId } = slack;
    const { unique, tag } = slack.fixture;
    const ids = names(tag);
    const [channel, mina, joon] = [ids.channel("L"), ids.user("1"), ids.user("2")];
    const title = `Lost Slack thread ${unique}`;
    await fakeSlackUser(mina, { name: `mina${tag}`, display_name: `Mina ${tag}` });
    await fakeSlackUser(joon, { name: `joon${tag}`, display_name: `Joon ${tag}` });
    await fakeSlackChannel(channel, { name: `lost-${tag}`, kind: "private" });
    await fakeSlackMessage(channel, root, { user: mina, text: `Lost marker ${tag}` });
    await fakeSlackMessage(channel, "1762766040.000200", { user: joon, thread_ts: root, text: `Lost reply ${tag}` });
    grantChannelScope(topic, ownerId, "fake-slack", channel);
    const link = permalink(channel, root);
    const previewed = await slackPreview(owner, { source, channel, thread: link, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    const digest = JSON.parse(previewed.text).sha256 as string;

    // The registration commits but its response is lost: the recovery stands outside the form and says the outcome is unknown.
    const lostRegistration = await loseNextResponse(owner, "register_conversation");
    await previewed.preview.getByRole("button", { name: "Register conversation", exact: true }).click();
    const retry = retryRegisteringConversation(owner);
    await expect(retry).toBeVisible();
    await expect(owner.getByText(conversationUnknown, { exact: true })).toBeVisible();
    await expect(conversationFailure(owner)).toHaveText(conversationUnknown);
    const lost = lostRegistration();
    const lostPayload = JSON.parse(lost.body) as { request: RegisterRequest };
    expect(lostPayload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-slack", channel, unit: { kind: "thread", link }, title, expectation: { kind: "fetched", sha256: digest },
    });
    const lostReceipt = JSON.parse(lost.text) as Receipt;
    expect(Object.keys(lostReceipt).sort()).toEqual(receiptKeys);
    expect(await fakeSlackStats(channel)).toEqual({ info: 2, replies: 2, history: 0 });

    // A live update, the form closing and an explicit Reload keep the retained request and its recovery.
    const fenceTitle = `Lost Slack fence ${unique}`;
    fence(slack, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(retry).toBeVisible();
    const opener = owner.getByRole("button", { name: "Register a material", exact: true });
    await opener.click();
    await expect(opener).toHaveAttribute("aria-expanded", "false");
    await expect(retry).toBeVisible();
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("material", lostReceipt.material_id)}`).getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.getByText(conversationUnknown, { exact: true })).toBeVisible();
    await expect(retry).toBeVisible();

    // The retry is the same request; it returns the original receipt without reading again or recording a second material.
    const [{ response: receipt, text: receiptText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("register_conversation")),
      retry.click(),
    ]);
    expect(receipt.ok(), receiptText).toBe(true);
    expect(receipt.request().postData()).toBe(lost.body);
    expect(JSON.parse(receiptText)).toEqual(lostReceipt);
    await slackRegistered(owner, lostReceipt);
    await expect(retry).toBeHidden();
    await expect(owner.getByText(conversationUnknown, { exact: true })).toHaveCount(0);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(1);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(2);
    expect(await fakeSlackStats(channel), "the retry replayed without a read").toEqual({ info: 2, replies: 2, history: 0 });
  } finally { await slack.fixture.close(); }
});
