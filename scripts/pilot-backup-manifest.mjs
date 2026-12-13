// Manifest helper of scripts/pilot-backup.sh. No dependencies; sha256 is computed on the host over the files themselves.
//
//   node scripts/pilot-backup-manifest.mjs create <backup-dir> <kind>
//       Writes <backup-dir>/manifest.json (mode 0600) from db.dump and every file under objects/. The release record entry
//       and the live database state come from the environment variables RELEASE_JSON and DB_STATE_JSON (JSON text; "null"
//       or unset means null).
//   node scripts/pilot-backup-manifest.mjs verify <backup-dir>
//       Recomputes the digests, requires no extra and no missing object; exit 1 with the first problem on stderr.
//   node scripts/pilot-backup-manifest.mjs kind <backup-dir>        prints the kind recorded in the manifest
//   node scripts/pilot-backup-manifest.mjs db-state <backup-dir>    prints "<migrations_applied_max> <ledger_event_schema_max>"
//                                                                    from the manifest, or nothing when it has none
//   node scripts/pilot-backup-manifest.mjs compare-listing <backup-dir>   (rclone `lsjson -R --files-only` on stdin)
//       The bucket listing must equal the manifest's objects: the same keys with the same sizes.
// Manifest: {version: 1, created_at, kind, db_dump: {file, bytes, sha256}, objects: [{key, bytes, sha256}], release, db_state}.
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

/** The set must be real: a real directory, a real `objects/` directory, regular marker and dump; no symbolic link. */
async function assertSet(dir) {
  const top = await lstat(dir);
  if (top.isSymbolicLink() || !top.isDirectory()) throw new Error(`${dir} is not a real directory`);
  const objects = await lstat(join(dir, "objects"));
  if (objects.isSymbolicLink() || !objects.isDirectory()) throw new Error("objects/ is not a real directory");
  for (const name of [MARKER, DUMP]) {
    const entry = await lstat(join(dir, name));
    if (!entry.isFile()) throw new Error(`${name} is not a regular file`);
  }
}

const validState = state => Number.isSafeInteger(state?.migrations_applied_max) && state.migrations_applied_max >= 0 && Number.isSafeInteger(state?.ledger_event_schema_max) && state.ledger_event_schema_max >= 0;

async function describe(dir) {
  await assertSet(dir);
  const dumpPath = join(dir, DUMP);
  const dump = { file: DUMP, bytes: (await lstat(dumpPath)).size, sha256: await digest(dumpPath) };
  const objects = [];
  for (const { key, path } of (await walk(join(dir, "objects"))).sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))) {
    objects.push({ key, bytes: (await lstat(path)).size, sha256: await digest(path) });
  }
  return { dump, objects };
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
  const { dump, objects } = await describe(dir);
  const manifest = {
    version: 1,
    created_at: new Date().toISOString(),
    kind,
    db_dump: dump,
    objects,
    release: parseJson(process.env.RELEASE_JSON, "RELEASE_JSON"),
    db_state: parseJson(process.env.DB_STATE_JSON, "DB_STATE_JSON"),
  };
  if (!validState(manifest.db_state)) fail("DB_STATE_JSON must hold non-negative integers migrations_applied_max and ledger_event_schema_max");
  const tmp = join(dir, ".manifest.json.tmp");
  await writeFile(tmp, `${JSON.stringify(manifest, null, 2)}\n`, { mode: 0o600 });
  await chmod(tmp, 0o600);
  await rename(tmp, join(dir, "manifest.json"));
  console.log(`manifest: ${objects.length} object(s), dump ${dump.bytes} bytes`);
}

async function load(dir) {
  let manifest;
  try {
    if (!(await lstat(join(dir, "manifest.json"))).isFile()) throw new Error("manifest.json is not a regular file");
    manifest = JSON.parse(await readFile(join(dir, "manifest.json"), "utf8"));
  } catch (error) {
    fail(`cannot read manifest.json: ${error.message}`);
  }
  if (manifest?.version !== 1) fail("manifest.json: unsupported version");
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
  return manifest;
}

async function verify(dir) {
  const manifest = await load(dir);
  const { dump, objects } = await (async () => {
    try {
      return await describe(dir);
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
  console.log(`verified: ${DUMP} and ${manifest.objects.length} object(s) match the manifest`);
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
if (!dir) fail("usage: pilot-backup-manifest.mjs create|verify|kind|db-state|compare-listing <backup-dir> [kind]");
try {
  if (mode === "create") await create(dir, kind);
  else if (mode === "verify") await verify(dir);
  else if (mode === "kind") console.log((await load(dir)).kind);
  else if (mode === "db-state") {
    const state = (await load(dir)).db_state;
    if (Number.isSafeInteger(state?.migrations_applied_max) && Number.isSafeInteger(state?.ledger_event_schema_max)) {
      console.log(`${state.migrations_applied_max} ${state.ledger_event_schema_max}`);
    }
  } else if (mode === "compare-listing") await compareListing(dir);
  else fail(`unknown mode '${mode}'`);
} catch (error) {
  fail(error.message);
}
