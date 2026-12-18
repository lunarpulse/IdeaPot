import { spawnSync } from "node:child_process";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { chmodSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { Browser, BrowserContext, Locator, Page } from "@playwright/test";
import {
  compactViewport, deletionStage, expectExperienceFloor, materialState, materialsName, openEvidence, pendingDeletionHeading, recordAnchor, recordNotDurable, recoveryEnv,
  seedTopicAccounts, signIn, uuids, workbench,
} from "./support";
import type { Locale } from "./support";

// 8.12 integration check. Everything here is synthetic: invented titles and bodies, a signing key of random bytes made by the spec,
// scratch ledgers made and dropped by the spec. A run of it is not pilot evidence.

const ownerPassword = process.env.TRACER_OWNER_PASSWORD;
const observerPassword = process.env.TRACER_OBSERVER_PASSWORD;
if (!process.env.IDEAPOT_CLI || !ownerPassword || !observerPassword) throw new Error("Set IDEAPOT_CLI and the TRACER owner and observer passwords");

type Outcome = { code: number; stdout: string; stderr: string };

/** `CAUSE_NAMESPACE` of crates/application/src/services/material_deletion.rs: the cause id of a deletion request derives from it. */
const causeNamespace = "3d1a7c52-9e04-4b6f-8a21-c0de81000001";
const desktopViewport = { width: 1440, height: 900 };
const pendingHeading = { en: pendingDeletionHeading, ko: "삭제 확인 중인 자료" } as const;
/** The sentences of the catalog (`crates/web/src/i18n/{en,ko}.rs`, 8.9) this flow reads on the requester's row. */
const sentences = {
  en: {
    texts: "The stored original text is not confirmed removed.",
    copy: "A backup or provider copy is not yet confirmed gone.",
    recordNotDurable: recordNotDurable.en,
    confirmedNotice: "Checked again. Deletion is confirmed.",
    confirmedHeading: "Material whose deletion is confirmed",
    confirmedNeedles: ["Deletion confirmed", "Deletion is confirmed", "Material whose deletion is confirmed"],
  },
  ko: {
    texts: "저장된 원문의 제거를 확인하지 못했습니다.",
    copy: "백업 또는 제공자 사본의 소멸이 아직 확인되지 않았습니다.",
    recordNotDurable: recordNotDurable.ko,
    confirmedNotice: "다시 확인했습니다. 삭제가 확인되었습니다.",
    confirmedHeading: "삭제가 확인된 자료",
    confirmedNeedles: ["삭제 확인됨", "삭제가 확인되었습니다", "삭제가 확인된 자료"],
  },
} as const;

/** UUID version 5 (RFC 9562): what `Uuid::new_v5` makes of `namespace` and `name`. */
function uuidV5(namespace: string, name: string): string {
  const bytes = Buffer.from(createHash("sha1").update(Buffer.from(namespace.replaceAll("-", ""), "hex")).update(name).digest().subarray(0, 16));
  bytes[6] = (bytes[6] & 0x0f) | 0x50;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = bytes.toString("hex");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

/** Runs the CLI with `env` and returns its exit code and both streams; a non-zero exit is data here, not an exception. */
function cliOutcome(args: string[], env: NodeJS.ProcessEnv): Outcome {
  const result = spawnSync(process.env.IDEAPOT_CLI!, args, { encoding: "utf8", env });
  if (result.error) throw result.error;
  return { code: result.status ?? -1, stdout: result.stdout, stderr: result.stderr };
}

function expectExit(outcome: Outcome, code: number, what: string) {
  expect(outcome.code, `${what}: ${outcome.stderr}`).toBe(code);
}

/** Every file of a local blob directory with its bytes (hex), so a spec can prove that a command left the directory exactly as it was. */
function directoryContents(directory: string): Record<string, string> {
  return Object.fromEntries(readdirSync(directory).sort().map((name) => [name, readFileSync(join(directory, name)).toString("hex")]));
}

/**
 * Runs one workbench command through the CLI as `as` like `support.workbench`, but returns the exit code and both streams: a deletion request prints its
 * result JSON on stdout and, after the removal pass the CLI runs once (8.19), one `deletion-removal: stage=...` line on stderr.
 */
function workbenchOutcome(directory: string, topic: string, as: string, action: unknown, env: NodeJS.ProcessEnv, commandId: string = randomUUID()): Outcome {
  const path = join(directory, `${randomUUID()}.json`);
  writeFileSync(path, JSON.stringify({ command_id: commandId, topic_id: topic, action }));
  return cliOutcome(["admin", "workbench", "--as", as, "--command", path], env);
}

const materialsOf = (page: Page, locale: Locale) => page.getByRole("region", { name: materialsName[locale], exact: true });

/** The notice of the row's last check (`delete-progress-{tail}-notice`), where the focus goes once the check button is gone. */
const noticeOf = (record: Locator, id: string) => record.locator(`[id="${recordAnchor("delete-progress", id)}-notice"]`);

async function expectNotConfirmed(scope: Locator, locale: Locale) {
  for (const needle of sentences[locale].confirmedNeedles) await expect(scope).not.toContainText(needle);
}

/** The row `scope` measured against the experience floor at 1440×900 and 390×844; the page ends at the desktop width. */
async function floorAtBothWidths(page: Page, scope: Locator, present: Locator[]) {
  for (const viewport of [desktopViewport, compactViewport]) {
    await page.setViewportSize(viewport);
    await expectExperienceFloor(scope, { present });
  }
  await page.setViewportSize(desktopViewport);
}

async function openAs(browser: Browser, contexts: BrowserContext[], handle: string, password: string, locale: Locale): Promise<{ context: BrowserContext; page: Page }> {
  const context = await browser.newContext({ viewport: desktopViewport });
  contexts.push(context);
  const page = await context.newPage();
  await signIn(page, handle, password);
  if (locale === "ko") await context.addCookies([{ name: "ip_locale", value: "ko", url: new URL(page.url()).origin }]);
  return { context, page };
}

test("a deletion is confirmed to the requester only after every operator step, and the operator's refusals change nothing", async ({ browser }) => {
  test.setTimeout(420_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-audit-"));
  const contexts: BrowserContext[] = [];
  try {
    const env = recoveryEnv();
    const unique = randomUUID();
    const titleA = `Audit flow deletion memo ${unique}`;
    const titleB = `Audit flow kept memo ${unique}`;
    const titleC = `Audit flow file memo ${unique}`;
    const label = `e2e-audit-${unique.slice(0, 8)}`;
    const copyDate = "2099-12-31";
    const en = sentences.en;
    const stage = deletionStage.en;

    // S0a: the operator connects this installation to its blob store (8.30), the step an existing installation takes once: the stack's ledger is bound to the
    // stack's own store (the CLI's default environment is the stack's, `process.env`), which already holds objects of the other specs, so the operator states
    // that it is the original store. The command is idempotent, so a stack that was bound before keeps its id. From here on only that store's absence counts.
    const bound = cliOutcome(["deletion-store", "bind", "--confirm-original-store"], env);
    expectExit(bound, 0, "deletion-store bind of the stack's own store");
    expect(bound.stdout).toMatch(/^deletion-store: ok bind store=[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/m);
    const probedOwn = cliOutcome(["deletion-store", "check"], env);
    expectExit(probedOwn, 0, "deletion-store check of the stack's own store");
    expect(probedOwn.stdout).toContain("check state=bound");

    // S0: a topic with an owner and an observer, two text materials A and B, and a small PDF original C. A's deletion is requested through the operator CLI
    // (the recovery record configured, so the request is recorded); the CLI removes A's stored text once right after it commits and prints the stage it read.
    const seeded = seedTopicAccounts(directory, `deletion-audit-${unique}`, {
      owner: "tracer_owner", title: `Deletion audit flow ${unique}`, purpose: `Prove a deletion end to end ${unique}`, members: ["tracer_observer"], related: [],
    });
    const topic = seeded.topic;
    const register = (title: string) => workbench(directory, topic, "tracer_owner", {
      RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null },
    }).target_id;
    const a = register(titleA);
    const b = register(titleB);

    const { page: owner } = await openAs(browser, contexts, "tracer_owner", ownerPassword!, "en");
    const { page: observer } = await openAs(browser, contexts, "tracer_observer", observerPassword!, "en");

    // C: an uploaded original (a header-only PDF, as attachments.spec.ts uploads) registered through the CLI with the returned reference.
    const upload = await owner.request.post(`/api/topics/${topic}/attachments?filename=${encodeURIComponent("file-memo.pdf")}`, {
      headers: { Origin: new URL(owner.url()).origin, "Content-Type": "application/octet-stream" },
      data: Buffer.from(`%PDF-1.4\n% audit flow ${unique}\n%%EOF\n`),
    });
    expect(upload.status(), "the upload route stores the PDF original").toBe(200);
    const attachment = await upload.json();
    const c = workbench(directory, topic, "tracer_owner", {
      RegisterMaterial: { filename: "file-memo.pdf", title: titleC, body: "", audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null, attachment },
    }).target_id;

    // A's request: the stdout is the unchanged result JSON, the stderr line names the judged stage (the record is configured and holds the request).
    const commandId = randomUUID();
    const requested = workbenchOutcome(directory, topic, "tracer_owner", { RequestMaterialDeletion: { material_id: a } }, env, commandId);
    expectExit(requested, 0, "request A's deletion");
    expect(JSON.parse(requested.stdout).target_id, "stdout is the result JSON").toBe(a);
    expect(requested.stderr).toMatch(/^deletion-removal: stage=remaining reasons=inventory-unattested$/m);
    expect(requested.stderr).not.toContain("record-not-durable");
    const request = uuidV5(causeNamespace, `${seeded.accountId("tracer_owner")}:${commandId}:${topic}:${a}`);

    const operator = (args: string[]) => cliOutcome(args, env);
    const statusOf = () => operator(["deletion-status", "--topic", topic, "--request", request]);
    const copyArgs = (action: string, ...rest: string[]) => ["deletion-copy", action, "--topic", topic, "--request", request, ...rest];
    const attest = (kind: "backup" | "provider") => operator(copyArgs("attest", "--kind", kind));

    const record = owner.locator(`#${recordAnchor("material", a)}`);
    const retry = record.getByRole("button", { name: stage.retry, exact: true });
    const reasonItem = (sentence: string) => record.getByRole("listitem").filter({ hasText: sentence });
    const expectObserverSeesNothing = async () => {
      await openEvidence(observer, topic);
      await expect(observer.locator(`#${recordAnchor("material", b)}`).getByRole("heading", { name: titleB, exact: true })).toBeVisible();
      await expect(observer.locator(`#${recordAnchor("material", a)}`)).toHaveCount(0);
      await expect(observer.getByText(pendingDeletionHeading, { exact: true })).toHaveCount(0);
      await expect(observer.locator("main")).not.toContainText(titleA);
      await expectNotConfirmed(observer.locator("main"), "en");
    };

    // S1: the request is recorded and the CLI has already removed the stored text: the row says the removal is confirmed and only the operator's steps remain.
    await openEvidence(owner, topic);
    await expect(record.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(reasonItem(stage.unattested)).toBeVisible();
    await expect(reasonItem(en.texts)).toHaveCount(0);
    await expectNotConfirmed(record, "en");
    await expect(materialsOf(owner, "en")).not.toContainText(titleA);
    await expect(owner.locator(`#${recordAnchor("material", b)}`).getByRole("heading", { name: titleB, exact: true })).toBeVisible();
    await floorAtBothWidths(owner, record, [retry]);
    await expectObserverSeesNothing();
    const removed = statusOf();
    expectExit(removed, 19, "deletion-status after the CLI's removal");
    expect(removed.stdout).toContain("texts=removed");
    expect(removed.stdout).not.toContain("texts-not-removed");
    expect(removed.stdout).toContain("complete=false");

    // S2: the requester checks again once: the removal is idempotent, so the stage is the same and the row's retry and its announcement still work.
    await retry.click();
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(reasonItem(stage.unattested)).toBeVisible();
    await expect(reasonItem(en.texts)).toHaveCount(0);
    // The recovery record is configured and holds the request: its reason must not be among the open ones.
    await expect(reasonItem(en.recordNotDurable)).toHaveCount(0);
    await expect(reasonItem(en.copy)).toHaveCount(0);
    await expectNotConfirmed(record, "en");
    const unattested = statusOf();
    expectExit(unattested, 19, "deletion-status after the first check");
    expect(unattested.stdout).toContain("inventory-unattested:backup");
    expect(unattested.stdout).toContain("inventory-unattested:provider");
    expect(unattested.stdout).not.toContain("record-not-durable");
    expect(unattested.stdout).not.toContain("texts-not-removed");

    // S2b: the operator's refusals need a request whose removal is really not confirmed. C is a file material: its object sits in the stack's store, the one
    // bound at S0a. Three other directories stand for a CLI pointed at the wrong store (this command's environment only): an empty one, an unconnected one that
    // holds a file and no marker, and one marked by another installation. No absence read there may count: the request of C through the first one removes the
    // texts and cannot confirm the key, and status and both inventory statements through any of the three stay unconfirmed while the real object remains.
    const wrongStores = {
      empty: mkdtempSync(join(directory, "empty-blobs-")),
      unconnected: mkdtempSync(join(directory, "unconnected-blobs-")),
      foreign: mkdtempSync(join(directory, "foreign-blobs-")),
    };
    writeFileSync(join(wrongStores.unconnected, randomUUID()), `an original of another installation ${unique}`);
    writeFileSync(join(wrongStores.foreign, ".ideapot-store-id"), `${randomUUID()}\n`);
    const wrongEnv = (blobDirectory: string): NodeJS.ProcessEnv => ({ ...env, IDEAPOT_BLOB_BACKEND: "local", IDEAPOT_BLOB_DIR: blobDirectory });
    const untouched = Object.fromEntries(Object.entries(wrongStores).map(([name, blobDirectory]) => [name, directoryContents(blobDirectory)]));
    const commandIdC = randomUUID();
    const requestedC = workbenchOutcome(directory, topic, "tracer_owner", { RequestMaterialDeletion: { material_id: c } }, wrongEnv(wrongStores.empty), commandIdC);
    expectExit(requestedC, 0, "request C's deletion with the blob settings pointed at an empty directory");
    expect(JSON.parse(requestedC.stdout).target_id, "stdout is the result JSON").toBe(c);
    // The removal pass could not read the key as absent in a store that is not the ledger's: the file is still open and the stage says so.
    expect(requestedC.stderr).toMatch(/^deletion-removal: stage=removing reasons=blobs-not-removed,inventory-unattested$/m);
    const requestC = uuidV5(causeNamespace, `${seeded.accountId("tracer_owner")}:${commandIdC}:${topic}:${c}`);
    const statusOfC = () => operator(["deletion-status", "--topic", topic, "--request", requestC]);
    for (const [name, blobDirectory] of Object.entries(wrongStores)) {
      const through = (args: string[]) => cliOutcome(args, wrongEnv(blobDirectory));
      const wrongStatus = through(["deletion-status", "--topic", topic, "--request", requestC]);
      expectExit(wrongStatus, 19, `deletion-status of C read through the ${name} directory`);
      expect(wrongStatus.stdout, `the ${name} directory`).toContain("texts=removed");
      expect(wrongStatus.stdout, `the ${name} directory`).toContain("blobs=present");
      expect(wrongStatus.stdout, `the ${name} directory`).toContain("blobs-not-removed");
      expect(wrongStatus.stdout, `the ${name} directory`).not.toContain("blobs=removed");
      expect(wrongStatus.stdout, `the ${name} directory`).toContain("complete=false");
      for (const kind of ["backup", "provider"]) {
        expectExit(through(["deletion-copy", "attest", "--topic", topic, "--request", requestC, "--kind", kind]), 21, `attest ${kind} of C through the ${name} directory`);
      }
      const probe = through(["deletion-store", "check"]);
      expectExit(probe, 22, `deletion-store check through the ${name} directory`);
      expect(probe.stderr).toContain(`deletion-store: FAIL ${name === "foreign" ? "mismatch" : "unbound"}: `);
    }
    // No command created, changed or removed anything in a directory it was pointed at: no marker, no object, the foreign marker's bytes untouched.
    for (const [name, blobDirectory] of Object.entries(wrongStores)) expect(directoryContents(blobDirectory), `the ${name} directory`).toEqual(untouched[name]);
    // The operator's own default environment (the stack's store) still holds C's bytes: it reads the key present, the judgment is not complete and says why.
    const unremoved = statusOfC();
    expectExit(unremoved, 19, "deletion-status of C with its key still in the object store");
    expect(unremoved.stdout).toContain("texts=removed");
    expect(unremoved.stdout).toContain("blobs=present");
    expect(unremoved.stdout).toContain("blobs-not-removed");
    expect(unremoved.stdout).toContain("complete=false");
    // The operator's inventory statement is refused while the removal is not read as done, and it writes nothing.
    const refused = operator(["deletion-copy", "attest", "--topic", topic, "--request", requestC, "--kind", "backup"]);
    expectExit(refused, 21, "attest before the removal is read");
    expectExit(operator(["deletion-copy", "attest", "--topic", topic, "--request", requestC, "--kind", "provider"]), 21, "attest of the provider inventory before the removal is read");
    const afterRefusal = statusOfC();
    expectExit(afterRefusal, 19, "deletion-status of C after the refused attest");
    expect(afterRefusal.stdout).toBe(unremoved.stdout);
    // The requester's row for C is still removing; the check removes the key through the server and the row leaves that stage.
    await openEvidence(owner, topic);
    const recordC = owner.locator(`#${recordAnchor("material", c)}`);
    await expect(recordC.getByRole("heading", { name: pendingDeletionHeading, exact: true })).toBeVisible();
    await expect(materialState(recordC)).toContainText(stage.removing);
    await expectNotConfirmed(recordC, "en");
    await expect(materialsOf(owner, "en")).not.toContainText(titleC);
    await openEvidence(observer, topic);
    await expect(observer.locator("main")).not.toContainText(titleC);
    await expect(observer.locator(`#${recordAnchor("material", c)}`)).toHaveCount(0);
    await recordC.getByRole("button", { name: stage.retry, exact: true }).click();
    await expect(recordC.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(materialState(recordC)).toContainText(stage.remaining);
    const keyRemoved = statusOfC();
    expectExit(keyRemoved, 19, "deletion-status of C after the server removed the key");
    expect(keyRemoved.stdout).toContain("blobs=removed");
    expect(keyRemoved.stdout).not.toContain("blobs-not-removed");

    // S3: a backup retained past today is registered, the early "gone" is refused, both inventories are attested.
    const registered = operator(copyArgs("register", "--kind", "backup", "--label", label, "--retain-until", copyDate));
    expectExit(registered, 0, "register the backup copy");
    const beforeEarlyGone = statusOf();
    const early = operator(copyArgs("gone", "--kind", "backup", "--label", label, "--evidence", "retention-elapsed"));
    expectExit(early, 20, "retention-elapsed before the end");
    const afterEarlyGone = statusOf();
    expect(afterEarlyGone.stdout).toBe(beforeEarlyGone.stdout);
    expectExit(attest("backup"), 0, "attest the backup inventory");
    expectExit(attest("provider"), 0, "attest the provider inventory");
    const retained = statusOf();
    expectExit(retained, 19, "deletion-status with the copy retained");
    expect(retained.stdout).toMatch(/ blockers=copy-retained:backup:until$/m);
    await retry.click();
    await expect(record.getByRole("status").filter({ hasText: stage.checked })).toBeVisible();
    await expect(reasonItem(en.copy)).toBeVisible();
    await expect(reasonItem(stage.unattested)).toHaveCount(0);
    await expectNotConfirmed(record, "en");
    // Nothing about the operator's copy reaches the requester: neither its label nor its date.
    await expect(owner.locator("main")).not.toContainText(label);
    await expect(owner.locator("main")).not.toContainText(copyDate);
    await openEvidence(owner, topic);
    await expect(materialState(record)).toContainText(stage.remaining);
    await expect(reasonItem(en.copy)).toBeVisible();
    await expectNotConfirmed(record, "en");
    await expectObserverSeesNothing();

    // The same row in Korean, read fresh: the sentences, the floor at both widths and still nothing confirmed.
    const ko = sentences.ko;
    const koStage = deletionStage.ko;
    const { page: koOwner } = await openAs(browser, contexts, "tracer_owner", ownerPassword!, "ko");
    await openEvidence(koOwner, topic);
    await expect(koOwner.locator("html")).toHaveAttribute("lang", "ko");
    const koRecord = koOwner.locator(`#${recordAnchor("material", a)}`);
    await expect(koRecord.getByRole("heading", { name: pendingHeading.ko, exact: true })).toBeVisible();
    await expect(materialState(koRecord)).toContainText(koStage.remaining);
    await expect(koRecord.getByRole("listitem").filter({ hasText: ko.copy })).toBeVisible();
    await expectNotConfirmed(koRecord, "ko");
    await expect(koOwner.locator("main")).not.toContainText(label);
    await expect(koOwner.locator("main")).not.toContainText(copyDate);
    await expect(materialsOf(koOwner, "ko")).not.toContainText(titleA);
    await floorAtBothWidths(koOwner, koRecord, [koRecord.getByRole("button", { name: koStage.retry, exact: true })]);

    // S4: the operator states the copy is gone. The row the requester holds is still the earlier read; only the next check confirms.
    const gone = operator(copyArgs("gone", "--kind", "backup", "--label", label, "--evidence", "operator-removed"));
    expectExit(gone, 0, "gone by the operator");
    const complete = statusOf();
    expectExit(complete, 0, "deletion-status once every step is done");
    expect(complete.stdout).toContain("complete=true");
    await expect(materialState(record)).toContainText(stage.remaining);
    await expectNotConfirmed(record, "en");
    await retry.click();
    await expect(record.getByRole("status").filter({ hasText: en.confirmedNotice })).toBeVisible();
    await expect(materialState(record)).toContainText(stage.confirmed);
    await expect(record.getByRole("heading", { name: en.confirmedHeading, exact: true })).toBeVisible();
    await expect(record.getByRole("button")).toHaveCount(0);
    await expect(noticeOf(record, a)).toBeFocused();
    await expect(record.getByRole("listitem")).toHaveCount(0);
    await floorAtBothWidths(owner, record, [noticeOf(record, a)]);
    // Read from the stores again after a reload: the same confirmation, with no button.
    await openEvidence(owner, topic);
    await expect(materialState(record)).toContainText(stage.confirmed);
    await expect(record.getByRole("button")).toHaveCount(0);
    await expect(materialsOf(owner, "en")).not.toContainText(titleA);
    await expectObserverSeesNothing();

    // S5: the recovery record is intact and its replay on the live stack is idempotent; nothing comes back.
    const checked = operator(["recovery-check", "--with-db"]);
    expectExit(checked, 0, "recovery-check --with-db");
    const head = /head=(\d+:[0-9a-f]{64})/.exec(checked.stdout)?.[1];
    expect(head, "recovery-check prints the record head").toBeTruthy();
    expect(Number(/deletions=(\d+)/.exec(checked.stdout)?.[1] ?? "0")).toBeGreaterThanOrEqual(1);
    // The accepted request carries its commit receipt in the record, so nothing is left unproven.
    expect(checked.stdout, "the accepted request is proven by its receipt").toMatch(/\bunproven=0\b/);
    const applied = operator(["recovery-apply", "--expected-head", head!]);
    expectExit(applied, 0, "recovery-apply");
    expect(Number(/deletions=(\d+)/.exec(applied.stdout)?.[1] ?? "0")).toBeGreaterThanOrEqual(1);
    // Nothing to settle: every request of the record carries its receipt, so the live-database resolution changes nothing.
    const resolved = operator(["recovery-resolve"]);
    expectExit(resolved, 0, "recovery-resolve");
    expect(resolved.stdout, "recovery-resolve finds every request settled").toMatch(/accepted=0 rejected=0 unresolved=0/);
    expectExit(statusOf(), 0, "deletion-status after the replay");
    await openEvidence(owner, topic);
    await expect(materialState(record)).toContainText(stage.confirmed);
    await expect(owner.locator(`#${recordAnchor("material", b)}`).getByRole("heading", { name: titleB, exact: true })).toBeVisible();
    await expect(owner.locator("main")).not.toContainText(titleA);
    await expectObserverSeesNothing();

    // S6: the signed checkpoint of the stack's own ledger, cut after the deletion events, verifies (the file is read, the stack's database is not changed).
    const trust = installOperator(directory, "operator");
    const ledgerId = randomUUID();
    const day = new Date().toISOString().slice(0, 10);
    const files = signCheckpoint(process.env, directory, "stack", ledgerId, day, trust.keyFile);
    const verified = verifyLedger(process.env, files.signed, ledgerId, trust.trustDir);
    const line = parseOk(verified, "verify-ledger on the stack's ledger");
    expect(line.signed).toBeGreaterThan(0);
    expect(line.observed).toBeGreaterThanOrEqual(line.signed);
  } finally {
    for (const context of contexts) await context.close();
    rmSync(directory, { recursive: true, force: true });
  }
});

// ── the signed checkpoint and the tampered copy ────────────────────────────────────────────────────────────────────────────

/** The operator's key (32 random bytes, mode 0600) and the trust directory holding its public key only. */
function installOperator(directory: string, name: string): { keyFile: string; trustDir: string } {
  const keyFile = join(directory, `${name}.key`);
  writeFileSync(keyFile, randomBytes(32), { mode: 0o600 });
  chmodSync(keyFile, 0o600);
  const trustDir = join(directory, `${name}-trust`);
  mkdirSync(trustDir);
  const publicFile = join(directory, `${name}.pub`);
  const made = cliOutcome(["checkpoint", "public-key", "--key-file", keyFile, "--out", publicFile], process.env);
  expectExit(made, 0, "checkpoint public-key");
  const keyId = /key_id=(\S+)/.exec(made.stdout)?.[1];
  expect(keyId, "public-key prints the key id").toBeTruthy();
  writeFileSync(join(trustDir, `${keyId}.pub`), readFileSync(publicFile));
  return { keyFile, trustDir };
}

/** `checkpoint prepare` (the latest cutoff unless given) from the ledger `env` names, then `sign`: returns the unsigned and signed file paths. */
function signCheckpoint(env: NodeJS.ProcessEnv, directory: string, name: string, ledgerId: string, day: string, keyFile: string, cutoff?: number): { unsigned: string; signed: string } {
  const unsigned = join(directory, `${name}.unsigned`);
  const signed = join(directory, `${name}.json`);
  expectExit(cliOutcome(["checkpoint", "prepare", "--ledger-id", ledgerId, "--day", day, ...(cutoff === undefined ? [] : ["--cutoff", String(cutoff)]), "--out", unsigned], env), 0, "checkpoint prepare");
  expectExit(cliOutcome(["checkpoint", "sign", "--input", unsigned, "--key-file", keyFile, "--out", signed], process.env), 0, "checkpoint sign");
  return { unsigned, signed };
}

function verifyLedger(env: NodeJS.ProcessEnv, file: string, ledgerId: string, trustDir: string): Outcome {
  return cliOutcome(["checkpoint", "verify-ledger", "--input", file, "--ledger-id", ledgerId, "--trust-dir", trustDir], env);
}

const okLine = /^checkpoint verify-ledger: ok signed_through=(\d+) observed_through=(\d+) unattested_after=(\d+) unattested_through=(\d+) previous=not_supplied\n$/;

function parseOk(outcome: Outcome, what: string): { signed: number; observed: number; after: number; through: number } {
  expectExit(outcome, 0, what);
  const found = okLine.exec(outcome.stdout);
  expect(found, `${what}: ${outcome.stdout}`).not.toBeNull();
  expect(outcome.stderr).toBe("");
  return { signed: Number(found![1]), observed: Number(found![2]), after: Number(found![3]), through: Number(found![4]) };
}

function expectInvalid(outcome: Outcome, detail: RegExp, what: string) {
  expectExit(outcome, 1, what);
  expect(outcome.stdout).toBe("");
  expect(outcome.stderr, what).toMatch(detail);
}

/** What a scratch ledger of the stack's own backend offers the spec: its environment, one stored event's tampering and its restoring, and its removal. */
type Scratch = {
  env: NodeJS.ProcessEnv;
  tamperPayload: () => Promise<void>;
  restorePayload: () => Promise<void>;
  remove: () => void;
};

/** A scratch PostgreSQL database `ideapot_ck_<hex>` on the stack's server, made and dropped through `psql`. */
function scratchPostgres(): Scratch {
  const server = new URL(process.env.DATABASE_URL ?? "postgres://postgres:5432");
  const name = `ideapot_ck_${randomBytes(6).toString("hex")}`;
  const psql = (database: string, sql: string) => {
    const result = spawnSync("psql", ["-X", "-q", "-v", "ON_ERROR_STOP=1", "-c", sql], {
      encoding: "utf8",
      env: { ...process.env, PGHOST: server.hostname, PGPORT: server.port || "5432", PGDATABASE: database },
    });
    if (result.error) throw result.error;
    if (result.status !== 0) throw new Error(`psql failed (${result.status}): ${result.stderr}`);
  };
  let created = false;
  psql("postgres", `CREATE DATABASE "${name}"`);
  created = true;
  return {
    env: { ...process.env, IDEAPOT_BACKEND: "postgres", DATABASE_URL: `postgres://${server.host}/${name}`, PGDATABASE: name },
    tamperPayload: async () => {
      psql(name, "CREATE TABLE tamper_backup AS SELECT sequence_number, payload FROM events WHERE sequence_number = 1");
      psql(name, "UPDATE events SET payload = '\\x00'::bytea WHERE sequence_number = 1");
    },
    restorePayload: async () => {
      psql(name, "UPDATE events SET payload = backup.payload FROM tamper_backup backup WHERE events.sequence_number = backup.sequence_number");
    },
    remove: () => {
      if (created) psql("postgres", `DROP DATABASE IF EXISTS "${name}" WITH (FORCE)`);
    },
  };
}

/** A scratch Turso ledger file under `directory`; SQLite reads and writes the file, so `node:sqlite` changes a stored event of it. */
function scratchTurso(directory: string): Scratch {
  const path = join(directory, "scratch-ledger.db");
  let saved: Uint8Array | undefined;
  return {
    env: { ...process.env, IDEAPOT_BACKEND: "turso", IDEAPOT_TURSO_DB_PATH: path },
    tamperPayload: async () => {
      // Dynamic: `node:sqlite` exists only on newer Node releases, and a PostgreSQL run of this spec must load without it.
      const { DatabaseSync } = await import("node:sqlite");
      const database = new DatabaseSync(path);
      try {
        const row = database.prepare("SELECT payload FROM events WHERE sequence_number = 1").get() as unknown as { payload: Uint8Array };
        saved = Uint8Array.from(row.payload);
        database.exec("UPDATE events SET payload = X'00' WHERE sequence_number = 1");
      } finally {
        database.close();
      }
    },
    restorePayload: async () => {
      if (!saved) throw new Error("No payload was saved before the tampering");
      // Dynamic for the same reason as in `tamperPayload`.
      const { DatabaseSync } = await import("node:sqlite");
      const database = new DatabaseSync(path);
      try {
        database.prepare("UPDATE events SET payload = ? WHERE sequence_number = 1").run(saved);
      } finally {
        database.close();
      }
    },
    remove: () => undefined,
  };
}

test("the signed checkpoint verifies a scratch ledger of this backend and fails exactly the altered, forged and tampered copies", async () => {
  test.setTimeout(240_000);
  const directory = mkdtempSync(join(tmpdir(), "ideapot-deletion-audit-ledger-"));
  const records: { case: string; exit: number; line: string }[] = [];
  const record = (name: string, outcome: Outcome) => {
    records.push({ case: name, exit: outcome.code, line: (outcome.code === 0 ? outcome.stdout : outcome.stderr).trim().replace(uuids, "<id>") });
  };
  let scratch: Scratch | undefined;
  try {
    scratch = process.env.IDEAPOT_BACKEND === "turso" ? scratchTurso(directory) : scratchPostgres();
    const env = scratch.env;
    const unique = randomUUID();
    const ledgerId = randomUUID();
    const day = new Date().toISOString().slice(0, 10);

    // The scratch ledger: migrated and seeded through the CLI with the same synthetic fixture, one material registered.
    expectExit(cliOutcome(["migrate"], env), 0, "migrate the scratch ledger");
    const seeded = seedTopicAccounts(directory, `deletion-audit-ledger-${unique}`, {
      owner: "tracer_owner", title: `Deletion audit ledger ${unique}`, purpose: `Verify a ledger ${unique}`, members: ["tracer_observer"], related: [],
    }, env);
    const register = (title: string) => workbench(directory, seeded.topic, "tracer_owner", {
      RegisterMaterial: { filename: "source.md", title, body: `# ${title}`, audience: "Topic members", original_location: null, source_revision: null, authored_at_micros: null },
    }, { env });
    register(`Audit ledger memo ${unique}`);

    const trust = installOperator(directory, "operator");
    const { unsigned, signed } = signCheckpoint(env, directory, "cp1", ledgerId, day, trust.keyFile);

    // (a) The signed prefix: everything stored is signed.
    const prefix = verifyLedger(env, signed, ledgerId, trust.trustDir);
    record("signed-prefix", prefix);
    const first = parseOk(prefix, "signed prefix");
    expect(first.signed).toBeGreaterThan(0);
    expect(first.observed).toBe(first.signed);
    expect(first.after).toBe(first.signed);

    // (b) An append after the signed cutoff stays outside the signature and is reported, not refused.
    register(`Audit ledger later memo ${unique}`);
    const appended = verifyLedger(env, signed, ledgerId, trust.trustDir);
    record("append-after-signing", appended);
    const second = parseOk(appended, "append after signing");
    expect(second.signed).toBe(first.signed);
    expect(second.observed).toBeGreaterThan(second.signed);
    expect(second.after).toBe(second.signed);

    // (c) An altered copy (one hex digit of a stream tail changed) and a copy signed by a key nobody trusts fail; the original still passes.
    const original = readFileSync(signed, "utf8");
    const tailKey = '"tail":"';
    expect(original.indexOf(tailKey), "the signed file names a stream tail").toBeGreaterThan(-1);
    const tailAt = original.indexOf(tailKey) + tailKey.length;
    const flipped = original[tailAt] === "0" ? "1" : "0";
    const alteredFile = join(directory, "cp1-altered.json");
    writeFileSync(alteredFile, `${original.slice(0, tailAt)}${flipped}${original.slice(tailAt + 1)}`);
    const altered = verifyLedger(env, alteredFile, ledgerId, trust.trustDir);
    record("altered-copy", altered);
    expectInvalid(altered, /^checkpoint verify-ledger: FAIL invalid: reason=signature\n$/, "altered copy");

    const stranger = join(directory, "stranger.key");
    writeFileSync(stranger, randomBytes(32), { mode: 0o600 });
    chmodSync(stranger, 0o600);
    const forgedFile = join(directory, "cp1-forged.json");
    expectExit(cliOutcome(["checkpoint", "sign", "--input", unsigned, "--key-file", stranger, "--out", forgedFile], process.env), 0, "sign with an untrusted key");
    const forged = verifyLedger(env, forgedFile, ledgerId, trust.trustDir);
    record("untrusted-key-copy", forged);
    expectInvalid(forged, /^checkpoint verify-ledger: FAIL invalid: reason=signature\n$/, "copy signed by an untrusted key");

    const stillOriginal = verifyLedger(env, signed, ledgerId, trust.trustDir);
    record("original-after-bad-copies", stillOriginal);
    expect(parseOk(stillOriginal, "the original file after the bad copies").signed).toBe(first.signed);

    // (d) One stored event of the scratch ledger changed: the check fails on exactly that copy and passes again once it is restored.
    await scratch.tamperPayload();
    const tampered = verifyLedger(env, signed, ledgerId, trust.trustDir);
    record("tampered-ledger-copy", tampered);
    expectInvalid(tampered, /^checkpoint verify-ledger: FAIL invalid: reason=payload stream=[0-9a-f-]{36} version=1\n$/, "tampered ledger copy");
    await scratch.restorePayload();
    const restored = verifyLedger(env, signed, ledgerId, trust.trustDir);
    record("restored-ledger-copy", restored);
    expect(parseOk(restored, "restored ledger copy").signed).toBe(first.signed);

    // (e) Preparing the checkpoint of an unchanged ledger twice gives the same bytes.
    const once = signCheckpoint(env, directory, "cp2", ledgerId, day, trust.keyFile);
    const twice = signCheckpoint(env, directory, "cp3", ledgerId, day, trust.keyFile);
    expect(readFileSync(twice.unsigned).equals(readFileSync(once.unsigned))).toBe(true);
  } finally {
    await test.info().attach("tamper-record", { body: JSON.stringify(records, null, 2), contentType: "application/json" });
    try {
      scratch?.remove();
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  }
});
