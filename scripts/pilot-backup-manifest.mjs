// Manifest helper of scripts/pilot-backup.sh. No dependencies; sha256 is computed on the host over the files themselves.
//
//   RECOVERY_HEAD=<seq>:<hex64> node scripts/pilot-backup-manifest.mjs create <backup-dir> <kind>
//       Writes <backup-dir>/manifest.json (mode 0600) from db.dump, every file under objects/ and every file under
//       recovery-record/ (the exported recovery record: <20 digits>.seg). The release record entry and the live database
//       state come from the environment variables RELEASE_JSON and DB_STATE_JSON (JSON text; "null" or unset means null);
//       RECOVERY_HEAD (required) is the head the exported record ends at.
//   node scripts/pilot-backup-manifest.mjs verify <backup-dir>
//       Recomputes the digests, requires no extra and no missing object or record file; exit 1 with the first problem on
//       stderr. It does not verify the record's chain.
//   node scripts/pilot-backup-manifest.mjs kind <backup-dir>        prints the kind recorded in the manifest
//   node scripts/pilot-backup-manifest.mjs db-state <backup-dir>    prints "<migrations_applied_max> <ledger_event_schema_max>"
//                                                                    from the manifest, or nothing when it has none
//   node scripts/pilot-backup-manifest.mjs recovery-head <backup-dir>   prints recovery_head; exit 1 for a version 1 manifest
//   node scripts/pilot-backup-manifest.mjs compare-listing <backup-dir>   (rclone `lsjson -R --files-only` on stdin)
//       The bucket listing must equal the manifest's objects: the same keys with the same sizes.
// Manifest: {version: 2, created_at, kind, db_dump: {file, bytes, sha256}, objects: [{key, bytes, sha256}], recovery_head,
// recovery_record: [{file, bytes, sha256}], release, db_state}. Version 1 (before 13.18: no recovery_head, no
// recovery-record/) still verifies, but `restore` refuses it (no cutoff to prove); new manifests are always version 2.
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { chmod, lstat, readFile, readdir, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";

const KINDS = ["scheduled", "pre-promotion"];
const DUMP = "db.dump";

const fail = message => {
  console.error(`pilot-backup-manifest: ${message}`);
  process.exit(1);
};

function digest(path) {
  return new Promise((resolve, reject) => {
    const hash = createHash("sha256");
    createReadStream(path).on("data", chunk => hash.update(chunk)).on("error", reject).on("end", () => resolve(hash.digest("hex")));
  });
}

/** Every regular file under `root` as {key, path}; a symbolic link or other special file is an error. */
async function walk(root, prefix = "") {
  const found = [];
  for (const entry of await readdir(join(root, prefix), { withFileTypes: true })) {
    const key = prefix === "" ? entry.name : `${prefix}/${entry.name}`;
    if (entry.isDirectory()) found.push(...(await walk(root, key)));
    else if (entry.isFile()) found.push({ key, path: join(root, ...key.split("/")) });
    else throw new Error(`objects/${key} is not a regular file`);
  }
  return found;
}

const MARKER = ".ideapot-backup";
const RECOVERY_DIR = "recovery-record";
const SEGMENT_NAME = /^[0-9]{20}\.seg$/;

/**
 * The set must be real: a real directory, a real `objects/` directory, regular marker and dump; no symbolic link. A
 * version 2 set also has a real `recovery-record/` directory; a version 1 set must not have one (it would be unlisted).
 */
async function assertSet(dir, version) {
  const top = await lstat(dir);
  if (top.isSymbolicLink() || !top.isDirectory()) throw new Error(`${dir} is not a real directory`);
  const objects = await lstat(join(dir, "objects"));
  if (objects.isSymbolicLink() || !objects.isDirectory()) throw new Error("objects/ is not a real directory");
  for (const name of [MARKER, DUMP]) {
    const entry = await lstat(join(dir, name));
    if (!entry.isFile()) throw new Error(`${name} is not a regular file`);
  }
  if (version >= 2) {
    const recovery = await lstat(join(dir, RECOVERY_DIR));
    if (recovery.isSymbolicLink() || !recovery.isDirectory()) throw new Error(`${RECOVERY_DIR}/ is not a real directory`);
  } else if (await lstat(join(dir, RECOVERY_DIR)).then(() => true, () => false)) {
    throw new Error(`${RECOVERY_DIR}/ exists but a version 1 manifest does not list it`);
  }
}

const validState = state => Number.isSafeInteger(state?.migrations_applied_max) && state.migrations_applied_max >= 0 && Number.isSafeInteger(state?.ledger_event_schema_max) && state.ledger_event_schema_max >= 0;

async function describe(dir, version) {
  await assertSet(dir, version);
  const dumpPath = join(dir, DUMP);
  const dump = { file: DUMP, bytes: (await lstat(dumpPath)).size, sha256: await digest(dumpPath) };
  const objects = [];
  for (const { key, path } of (await walk(join(dir, "objects"))).sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))) {
    objects.push({ key, bytes: (await lstat(path)).size, sha256: await digest(path) });
  }
  const recovery = [];
  if (version >= 2) {
    for (const { key, path } of (await walk(join(dir, RECOVERY_DIR))).sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))) {
      if (!SEGMENT_NAME.test(key)) throw new Error(`${RECOVERY_DIR}/${key} is not a <20 digits>.seg file`);
      recovery.push({ file: key, bytes: (await lstat(path)).size, sha256: await digest(path) });
    }
  }
  return { dump, objects, recovery };
}

const parseJson = (text, name) => {
  if (text === undefined || text === "" || text === "null") return null;
  try {
    return JSON.parse(text);
  } catch {
    return fail(`${name} is not JSON`);
  }
};

async function create(dir, kind) {
  if (!KINDS.includes(kind)) fail(`unknown kind '${kind}'`);
  const recoveryHead = process.env.RECOVERY_HEAD;
  if (!/^[0-9]+:[0-9a-f]{64}$/.test(recoveryHead ?? "")) fail("RECOVERY_HEAD must be <sequence>:<64 hex digits>");
  const { dump, objects, recovery } = await describe(dir, 2);
  const manifest = {
    version: 2,
    created_at: new Date().toISOString(),
    kind,
    db_dump: dump,
    objects,
    recovery_head: recoveryHead,
    recovery_record: recovery,
    release: parseJson(process.env.RELEASE_JSON, "RELEASE_JSON"),
    db_state: parseJson(process.env.DB_STATE_JSON, "DB_STATE_JSON"),
  };
  if (!validState(manifest.db_state)) fail("DB_STATE_JSON must hold non-negative integers migrations_applied_max and ledger_event_schema_max");
  const tmp = join(dir, ".manifest.json.tmp");
  await writeFile(tmp, `${JSON.stringify(manifest, null, 2)}\n`, { mode: 0o600 });
  await chmod(tmp, 0o600);
  await rename(tmp, join(dir, "manifest.json"));
  console.log(`manifest: ${objects.length} object(s), ${recovery.length} recovery record file(s), dump ${dump.bytes} bytes, recovery head ${recoveryHead}`);
}

async function load(dir) {
  let manifest;
  try {
    if (!(await lstat(join(dir, "manifest.json"))).isFile()) throw new Error("manifest.json is not a regular file");
    manifest = JSON.parse(await readFile(join(dir, "manifest.json"), "utf8"));
  } catch (error) {
    fail(`cannot read manifest.json: ${error.message}`);
  }
  // Version 1: before the recovery record (13.18); still verifiable, but it has no recovery_head. Version 2 requires it.
  if (manifest?.version !== 1 && manifest?.version !== 2) fail("manifest.json: unsupported version");
  if (!KINDS.includes(manifest.kind)) fail("manifest.json: unknown kind");
  if (!validState(manifest.db_state)) fail("manifest.json: db_state.migrations_applied_max and db_state.ledger_event_schema_max must be non-negative integers");
  if (manifest.db_dump?.file !== DUMP || !Number.isSafeInteger(manifest.db_dump.bytes) || !/^[0-9a-f]{64}$/.test(manifest.db_dump.sha256 ?? "")) {
    fail("manifest.json: malformed db_dump entry");
  }
  if (!Array.isArray(manifest.objects)) fail("manifest.json: objects is not a list");
  const seen = new Set();
  for (const object of manifest.objects) {
    const parts = typeof object?.key === "string" ? object.key.split("/") : [];
    if (parts.length === 0 || parts.some(part => part === "" || part === "." || part === "..") || object.key.includes("\0")) {
      fail(`manifest.json: unsafe object key ${JSON.stringify(object?.key)}`);
    }
    if (!Number.isSafeInteger(object.bytes) || !/^[0-9a-f]{64}$/.test(object.sha256 ?? "")) fail(`manifest.json: malformed entry for ${object.key}`);
    if (seen.has(object.key)) fail(`manifest.json: duplicate object ${object.key}`);
    seen.add(object.key);
  }
  if (manifest.version >= 2) {
    const head = /^([0-9]+):[0-9a-f]{64}$/.exec(manifest.recovery_head ?? "");
    if (!head) fail("manifest.json: recovery_head must be <sequence>:<64 hex digits>");
    if (!Array.isArray(manifest.recovery_record) || manifest.recovery_record.length === 0) fail("manifest.json: recovery_record must list the exported segments");
    const files = new Set();
    for (const file of manifest.recovery_record) {
      if (!SEGMENT_NAME.test(file?.file ?? "") || !Number.isSafeInteger(file.bytes) || !/^[0-9a-f]{64}$/.test(file.sha256 ?? "")) {
        fail(`manifest.json: malformed recovery_record entry ${JSON.stringify(file?.file)}`);
      }
      if (files.has(file.file)) fail(`manifest.json: duplicate recovery_record file ${file.file}`);
      files.add(file.file);
    }
    // Cheap offline consistency: the exported names are the contiguous sequences 0..head, so a missing or extra segment
    // file cannot be explained away. (The chain itself is verified by the CLI, not here.)
    const last = Number(head[1]);
    if (files.size !== last + 1) fail(`manifest.json: recovery_record holds ${files.size} file(s) but recovery_head says sequence ${last}`);
    for (let sequence = 0; sequence <= last; sequence += 1) {
      if (!files.has(`${String(sequence).padStart(20, "0")}.seg`)) fail(`manifest.json: recovery_record lacks segment ${sequence}`);
    }
  }
  return manifest;
}

async function verify(dir) {
  const manifest = await load(dir);
  const { dump, objects, recovery } = await (async () => {
    try {
      return await describe(dir, manifest.version);
    } catch (error) {
      return fail(`cannot read the backup set: ${error.message}`);
    }
  })();
  if (dump.bytes !== manifest.db_dump.bytes) fail(`${DUMP}: ${dump.bytes} bytes, manifest says ${manifest.db_dump.bytes}`);
  if (dump.sha256 !== manifest.db_dump.sha256) fail(`${DUMP}: sha256 differs from the manifest`);
  const actual = new Map(objects.map(object => [object.key, object]));
  for (const expected of manifest.objects) {
    const found = actual.get(expected.key);
    if (!found) fail(`object ${expected.key} is in the manifest but missing from objects/`);
    if (found.bytes !== expected.bytes) fail(`object ${expected.key}: ${found.bytes} bytes, manifest says ${expected.bytes}`);
    if (found.sha256 !== expected.sha256) fail(`object ${expected.key}: sha256 differs from the manifest`);
  }
  const listed = new Set(manifest.objects.map(object => object.key));
  for (const key of actual.keys()) if (!listed.has(key)) fail(`object ${key} is in objects/ but not in the manifest`);
  // Recovery record copy: the same digest rules. This does NOT verify the record's chain (that is the CLI's job at
  // restore time); it proves the exported bytes are the bytes that were exported.
  if (manifest.version >= 2) {
    const have = new Map(recovery.map(file => [file.file, file]));
    for (const expected of manifest.recovery_record) {
      const found = have.get(expected.file);
      if (!found) fail(`recovery-record/${expected.file} is in the manifest but missing`);
      if (found.bytes !== expected.bytes) fail(`recovery-record/${expected.file}: ${found.bytes} bytes, manifest says ${expected.bytes}`);
      if (found.sha256 !== expected.sha256) fail(`recovery-record/${expected.file}: sha256 differs from the manifest`);
    }
    const named = new Set(manifest.recovery_record.map(file => file.file));
    for (const file of have.keys()) if (!named.has(file)) fail(`recovery-record/${file} is not in the manifest`);
  }
  console.log(`verified: ${DUMP}, ${manifest.objects.length} object(s)${manifest.version >= 2 ? ` and ${manifest.recovery_record.length} recovery record file(s)` : ""} match the manifest`);
}

async function compareListing(dir) {
  const manifest = await load(dir);
  let text = "";
  for await (const chunk of process.stdin) text += chunk;
  let listing;
  try {
    listing = JSON.parse(text);
  } catch {
    fail("the bucket listing is not JSON");
  }
  if (!Array.isArray(listing)) fail("the bucket listing is not a list");
  const bucket = new Map(listing.filter(entry => !entry.IsDir).map(entry => [entry.Path, entry.Size]));
  for (const expected of manifest.objects) {
    if (!bucket.has(expected.key)) fail(`object ${expected.key} is in the manifest but not in the bucket`);
    if (bucket.get(expected.key) !== expected.bytes) fail(`object ${expected.key}: ${bucket.get(expected.key)} bytes in the bucket, manifest says ${expected.bytes}`);
  }
  const listed = new Set(manifest.objects.map(object => object.key));
  for (const key of bucket.keys()) if (!listed.has(key)) fail(`object ${key} is in the bucket but not in the manifest`);
  console.log(`bucket listing equals the manifest (${listed.size} object(s))`);
}

const [mode, dir, kind] = process.argv.slice(2);
if (!dir) fail("usage: pilot-backup-manifest.mjs create|verify|kind|db-state|recovery-head|compare-listing <backup-dir> [kind]");
try {
  if (mode === "create") await create(dir, kind);
  else if (mode === "verify") await verify(dir);
  else if (mode === "kind") console.log((await load(dir)).kind);
  else if (mode === "db-state") {
    const state = (await load(dir)).db_state;
    if (Number.isSafeInteger(state?.migrations_applied_max) && Number.isSafeInteger(state?.ledger_event_schema_max)) {
      console.log(`${state.migrations_applied_max} ${state.ledger_event_schema_max}`);
    }
  } else if (mode === "recovery-head") {
    const manifest = await load(dir);
    if (manifest.version < 2) fail("manifest.json is version 1 (taken before the recovery record existed): it has no recovery_head, so it cannot be restored through the replay gate");
    console.log(manifest.recovery_head);
  } else if (mode === "compare-listing") await compareListing(dir);
  else fail(`unknown mode '${mode}'`);
} catch (error) {
  fail(error.message);
}
