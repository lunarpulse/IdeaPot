import { createHash, randomBytes, randomUUID } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, Page, Response } from "@playwright/test";
import {
  cliLive, commandId, connectorSecret, containsJsonString, escape, events, fakeGitCommit, fakeGitHits, fakeGitRepo, form, gitDirect, gitFailure, gitNotAllowed, gitPreview, gitRecordSource,
  gitRegister, gitRegistered, gitSecretFile, gitUnknown, grantGitScope, importAgain, live, loseNextResponse, neverOffered, noLeaks, notified, openEvidence, openMembersFixture, probe,
  readAgainButton, ready, readyResponse, recordAnchor, registerMaterial, reloadWorkbench, replay, responseText, retryRegisteringGit, routes, run, signIn, refusalCode, expectUnknownTarget,
} from "./support";
import type { MembersFixture } from "./support";

// The versioned input budget the server enforces (`config/input-budget.json`, mounted at `/config` beside `/e2e` in compose).
const budget = JSON.parse(readFileSync(join(__dirname, "..", "config", "input-budget.json"), "utf8"));
if (budget.version !== 5) throw new Error("config/input-budget.json must be version 5");
const gitBudget = budget.git as { max_bytes: number; max_chars: number; timeout_ms: number };
for (const [name, value] of Object.entries(gitBudget)) {
  if (!Number.isSafeInteger(value) || value <= 0) throw new Error(`config/input-budget.json git.${name} must be a positive integer`);
}

// The fake Git host's checked-in repositories (`e2e/fixtures/connector-git.json`, loaded by `connector-fake` at start). Each test commits its own
// branch and paths through the control API, so reruns and the two backend profiles never share a document.
const fixture = JSON.parse(readFileSync(join(__dirname, "fixtures", "connector-git.json"), "utf8")).repositories;
const hugeBytes = fixture["team/handbook"].commits[0].files["docs/huge.md"].size_bytes as number;
if (!(hugeBytes > gitBudget.max_bytes)) throw new Error("The fixture's docs/huge.md must be larger than git.max_bytes");

// The allowed Git connection (`config/connectors-e2e.json`) as the **Git source** option names it, and its repositories.
const source = "Fake Git host";
const handbook = "team/handbook";
const locked = "team/locked";
const boundary = "Connection-internal document";

// Exact S-05 sentences (crates/web/src/git_material.rs, crates/wire/src/connector.rs, ConnectorIssue::describe).
const changed = "The document changed since your preview. Preview it again.";
const stored = "What will be stored: the repository, the path, the reference, the pinned commit, the collection time and the text copy below.";
const tracking = (branch: string) => `Tracking: branch ${branch} — newer commits are only observed, never adopted automatically.`;
const reasons = {
  notFile: "The path is not a regular file (a directory, symbolic link or submodule)",
  lfs: "The document is stored in Git LFS, which is not supported",
  tooLarge: "The document exceeds the size limit",
  format: "The document is not plain text or Markdown",
  notFound: "The source has no document at this address",
};
const utc = "-?\\d{4,}-\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2} UTC";
const requestKeys = ["command_id", "connection", "expectation", "path", "ref_kind", "reference", "repository", "title", "topic_id"];
const receiptKeys = ["cursor", "material_id"];

type RegisterRequest = {
  topic_id: string; command_id: string; connection: string; repository: string; path: string; ref_kind: string; reference: string; title: string;
  expectation: { kind: "fetched"; sha256: string; commit: string } | { kind: "unconfirmed" };
};
type Receipt = { material_id: string; cursor: string };
type Git = { fixture: MembersFixture; topic: string; owner: Page; observer: Page; consultant: Page; token: string; handles: { owner: string; observer: string; consultant: string } };

/** The stored text the server derives from fetched bytes: no BOM, LF line endings. */
const normalize = (body: string) => body.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n");
/** Independent oracles: SHA-256 of the normalized text's UTF-8 bytes, and the git blob id (`blob {length}\0` + bytes, SHA-1) of the bytes served. */
const sha256 = (text: string) => createHash("sha256").update(Buffer.from(text, "utf8")).digest("hex");
const blobId = (bytes: string) => createHash("sha1").update(Buffer.concat([Buffer.from(`blob ${Buffer.byteLength(bytes)}\0`), Buffer.from(bytes, "utf8")])).digest("hex");

const materialsOf = (page: Page) => page.getByRole("region", { name: "Materials", exact: true });
/** The alert that says exactly `text` (a field's own description repeats it without the alert role). */
const alerted = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: new RegExp(`^${escape(text)}$`) });

/**
 * Three accounts made for the test alone (a unique handle suffix, the tracer passwords): the owner (the registrant), an observer (member) on the
 * topic's evidence area, and a consultant who is signed in but no member. Their own fetch budget is the test's own: the per-member connector
 * admission window is never spent from the shared `tracer_owner`, which every other connector spec uses. The Git connection's token is this run's
 * own random one (never committed); the topic allows `/docs/` of the handbook and the whole locked repository, and nothing else.
 */
function seedGitMembers(fixture: MembersFixture, label: string) {
  const { unique, tag, directory } = fixture;
  const handles = { owner: `git_owner_${tag}`, observer: `git_observer_${tag}`, consultant: `git_consultant_${tag}` };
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
  const ownerId: string | undefined = seeded.people.find((entry: { handle: string }) => entry.handle === handles.owner)?.account_id;
  if (!topic || !ownerId) throw new Error(`Seed CLI omitted topic ${key} or its owner`);
  return { topic, ownerId, handles };
}

async function open(browser: Browser, label: string): Promise<Git> {
  const members = await openMembersFixture(browser, label);
  try {
    const { topic, ownerId, handles } = seedGitMembers(members, label);
    const passwords = [process.env.TRACER_OWNER_PASSWORD, process.env.TRACER_OBSERVER_PASSWORD, process.env.TRACER_CONSULTANT_PASSWORD];
    const token = `ideapot-git-${randomBytes(16).toString("hex")}`;
    connectorSecret(gitSecretFile, token);
    grantGitScope(topic, ownerId, "fake-git", handbook, "/docs/");
    grantGitScope(topic, ownerId, "fake-git", locked);
    for (const [index, handle] of [handles.owner, handles.observer, handles.consultant].entries()) {
      const password = passwords[index];
      if (!password) throw new Error(`Set the tracer password for ${handle}`);
      await signIn(members.pages[index], handle, password);
    }
    const [owner, observer, consultant] = members.pages;
    for (const page of [owner, observer]) await openEvidence(page, topic);
    return { fixture: members, topic, owner, observer, consultant, token, handles };
  } catch (error) {
    await members.close();
    throw error;
  }
}

/** A material the owner registers through the CLI for Topic members: a live update that is no Git document. */
const fence = ({ fixture, topic, handles }: Git, title: string) =>
  registerMaterial(fixture.directory, topic, handles.owner, { filename: "fence.md", title, body: `# ${title}`, audience: "Topic members" });

/**
 * A branch of this test's own (`e2e-{unique}`, started from `main`) with one Markdown document under `docs/e2e-{unique}/`, CRLF line endings and a
 * unique line, so the text can be traced in every response and DOM. Returns the commit id the host reports.
 */
async function commitDocument(repository: string, unique: string, name: string, marker: string) {
  const branch = `e2e-${unique}`;
  const path = `docs/e2e-${unique}/${name}`;
  const raw = `# Git notes ${unique}\r\n\r\n${marker}\r\n`;
  const sha = await fakeGitCommit(repository, { branch, from: "main", files: { [path]: { content: raw } } });
  return { branch, path, sha, raw, text: normalize(raw), marker };
}

test("a member previews an allowed Git document at a branch and a tag and registers it for themselves only, with its repository, path, pinned commit, tracked branch and stored copy, and no trace for other members or a nonmember", async ({ browser }) => {
  test.setTimeout(240_000);
  const git = await open(browser, "git-own");
  try {
    const { owner, observer, consultant, topic } = git;
    const { unique } = git.fixture;
    const title = `Git guide ${unique}`;
    const doc = await commitDocument(handbook, unique, "guide.md", `Handbook marker ${unique}`);
    const digest = sha256(doc.text);
    await probe(observer);

    // The preview reads the commit the branch names and the document at that commit, once each; nothing is recorded.
    const commitsBefore = (await fakeGitHits(handbook)).commits;
    const previewed = await gitPreview(owner, { source, repository: handbook, path: doc.path, kind: "Branch", reference: doc.branch, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(previewed.payload.request).toEqual({ topic_id: topic, connection: "fake-git", repository: handbook, path: doc.path, ref_kind: "branch", reference: doc.branch });
    const value = JSON.parse(previewed.text);
    expect(value).toMatchObject({
      outcome: "fetched", repository: handbook, path: doc.path, ref_kind: "branch", reference: doc.branch, tracked: true, commit: doc.sha, blob: blobId(doc.raw),
      source, boundary, sha256: digest, format: "Markdown", size_bytes: Buffer.byteLength(doc.raw), chars: doc.text.length, body: doc.text,
    });
    expect(await fakeGitHits(handbook, doc.path)).toBe(1);
    // Other runs read this repository's commits too, so only this test's own path counts exactly; the commit read is a lower bound.
    expect((await fakeGitHits(handbook)).commits).toBeGreaterThan(commitsBefore);
    const { preview } = previewed;
    await expect(preview.getByRole("heading", { name: "Preview", exact: true })).toBeVisible();
    for (const line of [
      `Source: ${source}`, `Source boundary: ${boundary}`, `Repository: ${handbook}`, `Path: ${doc.path}`, `Requested: branch ${doc.branch}`, `Pinned commit: ${doc.sha}`,
      `Blob: ${value.blob}`, tracking(doc.branch), `SHA-256: ${digest}`, `Format: Markdown · ${value.size_bytes} bytes · ${value.chars} characters`, stored,
    ]) await expect(preview.getByText(line, { exact: true })).toBeVisible();
    await expect(preview.getByText(new RegExp(`^Committed at: ${utc}$`))).toBeVisible();
    await expect(preview.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    expect(await preview.locator("pre").textContent()).toBe(doc.text);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(0);

    // Registering reads again, compares the commit and digest the member saw and records the material for its registrant only.
    const registered = await gitRegister<RegisterRequest>(owner, "Register Git document");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(Object.keys(registered.payload.request).sort()).toEqual(requestKeys);
    expect(registered.payload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-git", repository: handbook, path: doc.path, ref_kind: "branch", reference: doc.branch, title,
      expectation: { kind: "fetched", sha256: digest, commit: doc.sha },
    });
    const receipt = JSON.parse(registered.text) as Receipt;
    expect(Object.keys(receipt).sort()).toEqual(receiptKeys);
    expect(await fakeGitHits(handbook, doc.path), "one read at the preview and one at the registration").toBe(2);
    await gitRegistered(owner, receipt);

    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    await expect(record.getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(record.getByText(new RegExp(`^${git.handles.owner} · Version 1 · ${utc} · Only me$`))).toBeVisible();
    await expect(record.getByText("Channel: Git document", { exact: true })).toBeVisible();
    const block = gitRecordSource(record);
    for (const line of [
      `Source: ${source}`, `Source boundary: ${boundary}`, `Repository: ${handbook}`, `Path: ${doc.path}`, `Requested: branch ${doc.branch}`, `Reviewed commit: ${doc.sha}`,
      `Blob: ${String(value.blob).slice(0, 12)}…`, tracking(doc.branch), "Version kind: Git commit",
    ]) await expect(block.getByText(line, { exact: true })).toBeVisible();
    await expect(block.getByText(new RegExp(`^Committed at: ${utc}$`))).toBeVisible();
    await expect(block.getByText(new RegExp(`^Collected at: ${utc}$`))).toBeVisible();
    const storedDigest = block.getByText(/^Stored copy SHA-256: [0-9a-f]+…$/);
    expect(digest.startsWith((await storedDigest.innerText()).match(/^Stored copy SHA-256: ([0-9a-f]+)…$/)![1])).toBe(true);
    await expect(block.locator(`[title="${digest}"]`)).toHaveCount(1);
    await expect(block.getByText(/^Unconfirmed: /)).toHaveCount(0);
    await expect(record.getByText(`Original location: ${handbook}:${doc.path}`, { exact: true })).toBeVisible();
    await expect(record.getByText(`Original version: ${doc.sha}`, { exact: true })).toBeVisible();
    // A branch document is tracked, so its registrant can refresh it.
    await expect(record.getByRole("button", { name: "Refresh from source", exact: true })).toBeVisible();

    // A tag names a commit too, and is not tracked.
    const tagTitle = `Git guide at v1 ${unique}`;
    const tagged = await gitPreview(owner, { source, repository: handbook, path: "docs/guide.md", kind: "Tag", reference: "v1", title: tagTitle });
    expect(tagged.response.ok(), tagged.text).toBe(true);
    const tagValue = JSON.parse(tagged.text);
    expect(tagValue).toMatchObject({ outcome: "fetched", ref_kind: "tag", reference: "v1", tracked: false });
    expect(tagValue.commit).toMatch(/^[0-9a-f]{40}$/);
    await expect(tagged.preview.getByText("Requested: tag v1", { exact: true })).toBeVisible();
    await expect(tagged.preview.getByText("Not tracked: registered at a tag.", { exact: true })).toBeVisible();
    const taggedReceipt = JSON.parse((await gitRegister(owner, "Register Git document")).text) as Receipt;
    await gitRegistered(owner, taggedReceipt);
    const taggedBlock = gitRecordSource(owner.locator(`#${recordAnchor("material", taggedReceipt.material_id)}`));
    await expect(taggedBlock.getByText(`Reviewed commit: ${tagValue.commit}`, { exact: true })).toBeVisible();
    await expect(taggedBlock.getByText("Requested: tag v1", { exact: true })).toBeVisible();
    await expect(taggedBlock.getByText("Not tracked: registered at a tag.", { exact: true })).toBeVisible();
    await expect(taggedBlock.getByText(/^Tracking: /)).toHaveCount(0);
    await expect(owner.locator(`#${recordAnchor("material", taggedReceipt.material_id)}`).getByRole("button", { name: "Refresh from source", exact: true })).toHaveCount(0);

    // Positive fence: the owner's later Topic members material reaches the observer's stream and S-02; the Git documents did not.
    const fenceTitle = `Git fence ${unique}`;
    fence(git, fenceTitle);
    await expect.poll(() => notified(observer, topic, "material"), cliLive).toBe(1);
    await expect(observer.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(live);
    expect(await notified(observer, topic, "material")).toBe(1);
    const secrets = [title, tagTitle, doc.path, doc.marker, digest, doc.sha, tagValue.commit];
    for (const secret of secrets) expect(containsJsonString(await events(observer), secret), secret).toBe(false);
    const [observerRead] = await Promise.all([
      readyResponse<unknown>(
        observer, response => response.request().method() === "POST" && response.url().includes("read_topic_workbench_reflected") && response.request().postDataJSON()?.topic_id === topic,
        value => JSON.stringify(value).includes(fenceTitle),
      ),
      readAgainButton(observer).click(),
    ]);
    const observerText = observerRead.text;
    expect(observerText).toContain(fenceTitle);
    for (const secret of secrets) expect(observerText, secret).not.toContain(secret);
    await ready(observer);
    await noLeaks(observer, secrets);

    // A nonmember reads no topic at all: the topic's read is denied as `not found`, and no server function answer and no DOM carries the material or the fence.
    const topicRead = responseText(consultant, response => response.request().method() === "POST" && response.url().includes("/api/") && response.request().postDataJSON()?.topic_id === topic);
    topicRead.catch(() => {});
    const answers: Promise<string>[] = [];
    const collect = (response: Response) => {
      const url = response.url();
      if (url.includes("/api/") && !url.includes("/api/events")) answers.push(response.text().catch(() => ""));
    };
    consultant.on("response", collect);
    await consultant.goto(routes.evidence(topic));
    await expect(consultant.getByRole("heading", { name: "Topic unavailable" })).toBeVisible();
    consultant.off("response", collect);
    const denial = await topicRead;
    expect(denial.response.ok(), denial.text).toBe(false);
    expectUnknownTarget(denial.text);
    expect(answers.length).toBeGreaterThan(0);
    const deniedText = (await Promise.all(answers)).join("\n");
    for (const secret of [...secrets, fenceTitle]) expect(deniedText, secret).not.toContain(secret);
    for (const secret of [...secrets, fenceTitle]) expect(denial.text, secret).not.toContain(secret);
    await noLeaks(consultant, secrets);
    expect(await fakeGitHits(handbook, doc.path)).toBe(2);
  } finally { await git.fixture.close(); }
});

test("paths outside the grant, encoded or malformed paths, repositories outside the configuration or the topic's grants and other connections are refused alike before any request, and a nonmember's preview is not found", async ({ browser }) => {
  test.setTimeout(240_000);
  const git = await open(browser, "git-policy");
  try {
    const { owner, consultant, topic } = git;
    const { unique } = git.fixture;
    const doc = await commitDocument(handbook, unique, "guide.md", `Policy marker ${unique}`);
    await probe(owner);
    const secretPath = `secret/e2e-${unique}/keys.md`;

    // What the form lets a member type: every one is the same fixed sentence, no Register action, and the host is never asked.
    const paths = [secretPath, `docs/../${secretPath}`, `docs/%2e%2e/${secretPath}`, "docs\\x.md", "/docs/guide.md", "docsX/a.md"];
    for (const [index, path] of paths.entries()) {
      const refused = await gitPreview(owner, { source, repository: handbook, path, kind: "Branch", reference: "main", title: `Refused ${index} ${unique}` });
      expect(refused.response.ok(), `${path}: ${refused.text}`).toBe(false);
      expect(refusalCode(refused.text)).toEqual("GitNotAllowed");
      await expect(alerted(owner, gitNotAllowed)).toBeVisible();
      for (const button of ["Register Git document", "Register as unconfirmed"]) await expect(owner.getByRole("button", { name: button, exact: true })).toHaveCount(0);
    }
    expect(await fakeGitHits(handbook, secretPath), "no refusal asked the host for the path").toBe(0);

    // The form offers only what the topic allows: the granted repositories, none of the others.
    const valid = await gitPreview(owner, { source, repository: handbook, path: doc.path, kind: "Branch", reference: doc.branch, title: `Allowed ${unique}` });
    expect(valid.response.ok(), valid.text).toBe(true);
    const repositories = valid.form.getByRole("combobox", { name: "Repository", exact: true }).getByRole("option");
    await expect(repositories).toHaveText(["Choose explicitly", handbook, locked]);

    // Values the form never offers, sent straight to the server function: the same refusal, and the host is never asked.
    const direct = (repository: string, connection: string) => gitDirect(owner, valid.request, "preview_git_document", {
      request: { topic_id: topic, connection, repository, path: "docs/guide.md", ref_kind: "branch", reference: "main" },
    });
    const refusals: string[] = [];
    for (const [repository, connection] of [["team/ungranted", "fake-git"], ["outside/repo", "fake-git"], [handbook, "fake-docs"], [handbook, "unknown-connection"]]) {
      const refused = await direct(repository, connection);
      expect(refused.ok, `${repository} ${connection}: ${refused.text}`).toBe(false);
      expect(refusalCode(refused.text)).toEqual("GitNotAllowed");
      refusals.push(refused.text);
    }
    expect(new Set(refusals).size, "every refusal reads the same").toBe(1);
    expect(await fakeGitHits("team/ungranted")).toEqual({ commits: 0, contents: 0, history: 0, compare: 0 });
    expect(await fakeGitHits("outside/repo")).toEqual({ commits: 0, contents: 0, history: 0, compare: 0 });
    expect(await fakeGitHits(handbook, doc.path), "only the one allowed preview read the document").toBe(1);

    // A forged registration to a repository the topic does not allow is refused alike and reads nothing.
    await owner.route("**/*register_git_document*", async route => {
      const body = route.request().postDataJSON() as { request: RegisterRequest };
      await route.continue({ postData: JSON.stringify({ request: { ...body.request, repository: "team/ungranted" } }) });
    }, { times: 1 });
    const forged = await gitRegister(owner, "Register Git document");
    expect(forged.response.ok(), forged.text).toBe(false);
    expect(refusalCode(forged.text)).toEqual("GitNotAllowed");
    await expect(gitFailure(owner)).toHaveText(gitNotAllowed);
    expect(await fakeGitHits("team/ungranted")).toEqual({ commits: 0, contents: 0, history: 0, compare: 0 });
    expect(await fakeGitHits(handbook, doc.path)).toBe(1);

    // A nonmember's preview of this topic is the same `not found` as one of a topic that does not exist, and reads nothing.
    const body = (topicId: string) => ({ request: { topic_id: topicId, connection: "fake-git", repository: handbook, path: doc.path, ref_kind: "branch", reference: doc.branch } });
    const outsider = await replay(consultant, valid.request, body(topic));
    const missing = await replay(consultant, valid.request, body(randomUUID()));
    expect(outsider.ok).toBe(false);
    expectUnknownTarget(outsider.text);
    expect(outsider).toEqual(missing);
    expect(await fakeGitHits(handbook, doc.path)).toBe(1);

    // Fence: a later Topic members material is the only material of the topic; no refusal recorded anything.
    const fenceTitle = `Policy fence ${unique}`;
    fence(git, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);
    await expect(owner.getByText("Channel: Git document", { exact: true })).toHaveCount(0);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(1);
  } finally { await git.fixture.close(); }
});

test("a path that is not a regular file, a pointer, a size or a format that cannot be stored and a repository that denies the connection show one reason and register only as unconfirmed and a moved branch is refused without a write", async ({ browser }) => {
  test.setTimeout(300_000);
  const git = await open(browser, "git-failures");
  try {
    const { owner, observer, topic, token } = git;
    const { unique } = git.fixture;
    await probe(owner);
    await probe(observer);

    // Each is a closed reason, never a document: the host answered a link, a submodule, a directory or a pointer, or the path is no text. The
    // documents are this test's own (a branch and paths of its own), so a parallel backend never disturbs the exact request counts.
    const keys = "These keys are not for the docs grant";
    const keysPath = `secret/e2e-${unique}/keys.md`;
    const base = `docs/e2e-${unique}`;
    const matrix = `matrix-${unique}`;
    await fakeGitCommit(handbook, {
      branch: matrix, from: "main",
      files: {
        [keysPath]: { content: `# Keys\n\n${keys}.\n` },
        [`${base}/link.md`]: { symlink: keysPath },
        [`${base}/dangling.md`]: { symlink: `nowhere-${unique}.md` },
        [`${base}/vendor.md`]: { submodule: true },
        [`${base}/sub.md/a.md`]: { content: "# Sub document\n\nA document in a directory.\n" },
        [`${base}/big.md`]: { content: fixture[handbook].commits[0].files["docs/big.md"].content },
        [`${base}/huge.md`]: { size_bytes: hugeBytes },
        [`${base}/diagram.png`]: { content_base64: "iVBORw0KGgo=" },
        [`${base}/vendor`]: { submodule: true },
        [`${base}/plain/a.md`]: { content: "# Plain\n" },
      },
    });
    // Names that end in `.md` reach the host; a path with another extension or none is refused as no text before any request.
    const cases = [
      { path: `${base}/link.md`, reason: reasons.notFile, hit: true },
      { path: `${base}/dangling.md`, reason: reasons.notFile, hit: true },
      { path: `${base}/vendor.md`, reason: reasons.notFile, hit: true },
      { path: `${base}/sub.md`, reason: reasons.notFile, hit: true },
      { path: `${base}/big.md`, reason: reasons.lfs, hit: true },
      { path: `${base}/huge.md`, reason: reasons.tooLarge, hit: true },
      { path: `${base}/diagram.png`, reason: reasons.format, hit: false },
      { path: `${base}/vendor`, reason: reasons.format, hit: false },
      { path: `${base}/plain`, reason: reasons.format, hit: false },
    ];
    for (const { path, reason, hit } of cases) {
      const failed = await gitPreview(owner, { source, repository: handbook, path, kind: "Branch", reference: matrix });
      expect(failed.response.ok(), `${path}: ${failed.text}`).toBe(true);
      expect(JSON.parse(failed.text)).toMatchObject({ outcome: "unconfirmed", repository: handbook, path, reason });
      expect(failed.text).not.toContain(keys);
      await expect(failed.preview.getByText(`Could not fetch: ${reason}.`, { exact: true })).toBeVisible();
      await expect(failed.preview.getByRole("button", { name: "Register as unconfirmed", exact: true })).toBeVisible();
      await expect(failed.preview.getByRole("button", { name: "Register Git document", exact: true })).toHaveCount(0);
      expect(await fakeGitHits(handbook, path), `${path} is ${hit ? "asked for once" : "not asked for at all"}`).toBe(hit ? 1 : 0);
    }
    expect(await fakeGitHits(handbook, keysPath), "the file a link points at is never asked for").toBe(0);
    await noLeaks(owner, [keys]);

    // A branch that moved after the preview is refused, though the document did not change: what was seen is what is pinned.
    const moving = await commitDocument(handbook, unique, "moving.md", `Moving marker ${unique}`);
    const movingTitle = `Moving notes ${unique}`;
    const previewed = await gitPreview(owner, { source, repository: handbook, path: moving.path, kind: "Branch", reference: moving.branch, title: movingTitle });
    expect(previewed.response.ok(), previewed.text).toBe(true);
    expect(JSON.parse(previewed.text)).toMatchObject({ outcome: "fetched", commit: moving.sha });
    await fakeGitCommit(handbook, { branch: moving.branch, files: { [`docs/e2e-${unique}/other.md`]: { content: "Another document\n" } } });
    const moved = await gitRegister(owner, "Register Git document");
    expect(moved.response.ok(), moved.text).toBe(false);
    expect(refusalCode(moved.text)).toEqual("OnlineChanged");
    await expect(gitFailure(owner)).toHaveText(changed);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(0);
    expect(await notified(owner, topic, "material")).toBe(0);

    // A repository that denies the connection is `no document at this address`; the member may keep it as unconfirmed, never as evidence or AI context.
    const plan = await commitDocument(locked, unique, "plan.md", `Locked marker ${unique}`);
    const planTitle = `Locked plan ${unique}`;
    const denied = await gitPreview(owner, { source, repository: locked, path: plan.path, kind: "Branch", reference: plan.branch, title: planTitle });
    expect(denied.response.ok(), denied.text).toBe(true);
    expect(JSON.parse(denied.text)).toMatchObject({ outcome: "unconfirmed", repository: locked, path: plan.path, reason: reasons.notFound });
    await expect(denied.preview.getByText(`Could not fetch: ${reasons.notFound}.`, { exact: true })).toBeVisible();
    const registered = await gitRegister<RegisterRequest>(owner, "Register as unconfirmed");
    expect(registered.response.ok(), registered.text).toBe(true);
    expect(registered.payload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-git", repository: locked, path: plan.path, ref_kind: "branch", reference: plan.branch, title: planTitle,
      expectation: { kind: "unconfirmed" },
    });
    const receipt = JSON.parse(registered.text) as Receipt;
    await gitRegistered(owner, receipt);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(1);
    const record = owner.locator(`#${recordAnchor("material", receipt.material_id)}`);
    const block = gitRecordSource(record);
    await expect(block.getByText(`Unconfirmed: ${reasons.notFound}`, { exact: true })).toBeVisible();
    await expect(block.getByText(neverOffered, { exact: true })).toBeVisible();
    await expect(block.getByText(`Requested: branch ${plan.branch}`, { exact: true })).toBeVisible();
    for (const absent of [/^Reviewed commit: /, /^Committed at: /, /^Tracking: /, /^Stored copy SHA-256: /]) await expect(block.getByText(absent)).toHaveCount(0);
    const claim = await form(owner, "Record claim");
    await expect(claim.getByLabel(`${planTitle} v1`, { exact: true })).toHaveCount(0);

    // The operator allows the connection into the repository: Import again pins the branch's head and the material is a confirmed Git document.
    await fakeGitRepo(locked, { accept_bearer: [token] });
    const imported = await importAgain(record);
    expect(imported.response.ok(), imported.text).toBe(true);
    expect(JSON.parse(imported.text)).toMatchObject({ outcome: "imported", version: 2, reason: null });
    await expect(owner.getByText("Imported as version 2.", { exact: true })).toBeVisible();
    await expect(block.getByText(`Reviewed commit: ${plan.sha}`, { exact: true })).toBeVisible();
    await expect(block.getByText(tracking(plan.branch), { exact: true })).toBeVisible();
    await expect(block.getByText(/^Unconfirmed: /)).toHaveCount(0);
    await expect.poll(() => notified(owner, topic, "material"), cliLive).toBe(2);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(1);
  } finally { await git.fixture.close(); }
});

test("a lost registration response keeps its recovery through live updates, a closed form and Reload, and the retry sends the byte-identical request for one material without reading again", async ({ browser }) => {
  test.setTimeout(240_000);
  const git = await open(browser, "git-lost");
  try {
    const { owner, topic } = git;
    const { unique } = git.fixture;
    const title = `Lost Git notes ${unique}`;
    const doc = await commitDocument(handbook, unique, "lost.md", `Lost marker ${unique}`);
    const previewed = await gitPreview(owner, { source, repository: handbook, path: doc.path, kind: "Branch", reference: doc.branch, title });
    expect(previewed.response.ok(), previewed.text).toBe(true);

    // The registration commits but its response is lost: the recovery stands outside the form and says the outcome is unknown.
    const lostRegistration = await loseNextResponse(owner, "register_git_document");
    await previewed.preview.getByRole("button", { name: "Register Git document", exact: true }).click();
    const retry = retryRegisteringGit(owner);
    await expect(retry).toBeVisible();
    await expect(owner.getByText(gitUnknown, { exact: true })).toBeVisible();
    const lost = lostRegistration();
    const lostPayload = JSON.parse(lost.body) as { request: RegisterRequest };
    expect(lostPayload.request).toEqual({
      topic_id: topic, command_id: commandId, connection: "fake-git", repository: handbook, path: doc.path, ref_kind: "branch", reference: doc.branch, title,
      expectation: { kind: "fetched", sha256: sha256(doc.text), commit: doc.sha },
    });
    const lostReceipt = JSON.parse(lost.text) as Receipt;
    expect(Object.keys(lostReceipt).sort()).toEqual(receiptKeys);
    expect(await fakeGitHits(handbook, doc.path)).toBe(2);

    // A live update, the form closing and an explicit Reload keep the retained request and its recovery.
    const fenceTitle = `Lost Git fence ${unique}`;
    fence(git, fenceTitle);
    await expect(owner.getByRole("heading", { name: fenceTitle, exact: true })).toBeVisible(cliLive);
    await expect(retry).toBeVisible();
    const opener = owner.getByRole("button", { name: "Register a material", exact: true });
    await opener.click();
    await expect(opener).toHaveAttribute("aria-expanded", "false");
    await expect(retry).toBeVisible();
    await reloadWorkbench(owner);
    await expect(owner.locator(`#${recordAnchor("material", lostReceipt.material_id)}`).getByRole("heading", { name: title, exact: true })).toBeVisible();
    await expect(owner.getByText(gitUnknown, { exact: true })).toBeVisible();
    await expect(retry).toBeVisible();

    // The retry is the same request; it returns the original receipt without reading again or recording a second material.
    const [{ response: receipt, text: receiptText }] = await Promise.all([
      responseText(owner, candidate => candidate.request().method() === "POST" && candidate.url().includes("register_git_document")),
      retry.click(),
    ]);
    expect(receipt.ok(), receiptText).toBe(true);
    expect(receipt.request().postData()).toBe(lost.body);
    expect(JSON.parse(receiptText)).toEqual(lostReceipt);
    await gitRegistered(owner, lostReceipt);
    await expect(retry).toBeHidden();
    await expect(owner.getByText(gitUnknown, { exact: true })).toHaveCount(0);
    await expect(materialsOf(owner).getByRole("heading", { name: title, exact: true })).toHaveCount(1);
    await expect(materialsOf(owner).getByRole("article")).toHaveCount(2);
    expect(await fakeGitHits(handbook, doc.path), "the retry replayed without a read").toBe(2);
  } finally { await git.fixture.close(); }
});
