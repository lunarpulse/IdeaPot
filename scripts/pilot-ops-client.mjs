// Host-side client of the pilot operations rehearsal (scripts/verify-pilot-ops.sh). No dependencies.
//
//   node scripts/pilot-ops-client.mjs health <port> <root-ca.pem> [host=pilot.test]
//       HTTPS GET /health through the proxy on 127.0.0.1:<port>, certificate verified against the root CA; exit 0 on 200.
//   node scripts/pilot-ops-client.mjs upload <port> <root-ca.pem> <host> <topic-id> over|within <pdf-max-bytes>
//       Logs in as tracer_owner (TRACER_OWNER_PASSWORD) and uploads one PDF: `over` is one byte over <pdf-max-bytes>
//       and must be answered 413; `within` is a small PDF and must be answered 200 with a blob key (printed as "KEY <key>").
//   node scripts/pilot-ops-client.mjs s3-count <endpoint> <bucket> <access-key-id>
//       Counts the objects of the bucket with one signed ListObjectsV2 (path-style, SigV4); the secret key comes from
//       IDEAPOT_S3_SECRET_ACCESS_KEY, the region from IDEAPOT_S3_REGION (default us-east-1). Prints the count.
//   node scripts/pilot-ops-client.mjs s3-has <endpoint> <bucket> <access-key-id> <key>
//       The same listing with the key as prefix; exit 0 and "present" only when an object named exactly <key> exists.
//   node scripts/pilot-ops-client.mjs upload ... within <pdf-max-bytes> [label]
//       With a label the PDF's text is the label, so two uploads differ in content; "SHA256 <hex>" (of the uploaded bytes) is
//       printed after the key, then "ATTACHMENT <json>": the accepted answer's JSON body on one line, the object a
//       `RegisterMaterial` command takes as its `attachment`.
//   node scripts/pilot-ops-client.mjs login <port> <root-ca.pem> <host> <handle> <password-env-var> <cookie-file>
//       Logs in and writes the session cookie to <cookie-file> (mode 0600); prints only "login ok".
//   node scripts/pilot-ops-client.mjs status <port> <root-ca.pem> <host> <cookie-file|-> <path>
//       One GET through the proxy with the saved cookie (or none), answered by the headers: prints "STATUS <code>". A
//       200 stream such as /api/events is cut right after its headers.
//   node scripts/pilot-ops-client.mjs s3-sha256 <endpoint> <bucket> <access-key-id> <key>
//       Signed GET of one object; prints its sha256. Same credentials as s3-count.
//   node scripts/pilot-ops-client.mjs s3-keys <endpoint> <bucket> <access-key-id>
//       Prints every key of the bucket, one per line (exit 1 on any listing error, so an empty answer means an empty bucket).
//   node scripts/pilot-ops-client.mjs s3-save|s3-flip|s3-put-file|s3-delete <endpoint> <bucket> <access-key-id> <key> [file]
//       Recovery drill only: save an object to a file, flip one bit of it in place, put a file back, delete it (signed).
// The session cookie, the password and the secret key are never printed.
import { createHash, createHmac } from "node:crypto";
import { chmodSync, readFileSync, writeFileSync } from "node:fs";
import { request as httpRequest } from "node:http";
import { request as httpsRequest } from "node:https";

const [mode, ...args] = process.argv.slice(2);

/** One HTTPS request to the proxy at 127.0.0.1:<port>, verified against the root CA, under the name <host>. */
function secure({ port, ca, host, method, path, headers = {}, body, headOnly = false }) {
  return new Promise((resolve, reject) => {
    const req = httpsRequest(
      { host: "127.0.0.1", port: Number(port), servername: host, ca: readFileSync(ca), method, path, headers: { Host: host, ...headers }, timeout: 20_000 },
      res => {
        if (headOnly) {
          resolve({ status: res.statusCode ?? 0, headers: res.headers, text: "" });
          res.destroy();
          return;
        }
        const chunks = [];
        res.on("data", chunk => chunks.push(chunk));
        res.on("end", () => resolve({ status: res.statusCode ?? 0, headers: res.headers, text: Buffer.concat(chunks).toString("utf8") }));
      },
    );
    req.on("timeout", () => req.destroy(new Error("request timeout")));
    req.on("error", reject);
    req.end(body);
  });
}

async function health([port, ca, host = "pilot.test"]) {
  const response = await secure({ port, ca, host, method: "GET", path: "/health" });
  if (response.status !== 200) throw new Error(`/health answered ${response.status}`);
  console.log("health 200 over HTTPS");
}

/** A header-only PDF of exactly `size` bytes when given: it passes the `%PDF-` signature check. */
function pdf(text, size) {
  const head = Buffer.from(`%PDF-1.4\n% ${text}\n`);
  if (size === undefined) return Buffer.concat([head, Buffer.from("%%EOF\n")]);
  return Buffer.concat([head, Buffer.alloc(size - head.length, 0x20)]);
}

/** Logs in through the proxy and returns the `ip_session=<token>` cookie pair (never printed by callers). */
async function signIn(port, ca, host, handle, password) {
  const origin = `https://${host}`;
  const form = new URLSearchParams({ handle, password }).toString();
  const login = await secure({
    port, ca, host, method: "POST", path: "/api/login", body: form,
    headers: { Origin: origin, "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(form) },
  });
  const cookie = [login.headers["set-cookie"] ?? []].flat().map(value => value.split(";")[0]).find(value => value.startsWith("ip_session="));
  if (!cookie) throw new Error(`login issued no session (status ${login.status})`);
  return cookie;
}

async function login([port, ca, host, handle, passwordEnv, cookieFile]) {
  const password = process.env[passwordEnv ?? ""];
  if (!password || !handle || !cookieFile) throw new Error("need a handle, the name of an environment variable holding the password, and a cookie file");
  const cookie = await signIn(port, ca, host, handle, password);
  writeFileSync(cookieFile, `${cookie}\n`, { mode: 0o600 });
  chmodSync(cookieFile, 0o600);
  console.log("login ok");
}

async function status([port, ca, host, cookieFile, path]) {
  if (!path || !cookieFile) throw new Error("need a cookie file (or -) and a path");
  const headers = { Accept: "text/event-stream" };
  if (cookieFile !== "-") headers.Cookie = readFileSync(cookieFile, "utf8").trim();
  const response = await secure({ port, ca, host, method: "GET", path, headers, headOnly: true });
  console.log(`STATUS ${response.status}`);
}

async function upload([port, ca, host, topic, which, maxBytes, label = "within the limit"]) {
  const password = process.env.TRACER_OWNER_PASSWORD;
  if (!password || !topic || !["over", "within"].includes(which) || !/^\d+$/.test(maxBytes ?? "")) throw new Error("need TRACER_OWNER_PASSWORD, a topic id, over|within and the PDF byte limit");
  const origin = `https://${host}`;
  const cookie = await signIn(port, ca, host, "tracer_owner", password);
  const send = (name, data) =>
    secure({
      port, ca, host, method: "POST", path: `/api/topics/${topic}/attachments?filename=${encodeURIComponent(name)}`, body: data,
      headers: { Origin: origin, Cookie: cookie, "Content-Type": "application/octet-stream", "Content-Length": data.length },
    });
  if (which === "over") {
    const over = await send("over-limit.pdf", pdf("over", Number(maxBytes) + 1));
    if (over.status !== 413) throw new Error(`the PDF over the limit of ${maxBytes} bytes was answered ${over.status}, not 413`);
    console.log(`over the limit (${Number(maxBytes) + 1} bytes): 413 ${over.text.trim()}`);
    return;
  }
  const small = pdf(label);
  if (small.length > Number(maxBytes)) throw new Error(`the test PDF (${small.length} bytes) does not fit the limit ${maxBytes}`);
  const ok = await send("within-limit.pdf", small);
  if (ok.status !== 200) throw new Error(`the PDF within the limit was answered ${ok.status}: ${ok.text.trim()}`);
  const answer = JSON.parse(ok.text);
  const key = answer?.blob?.key;
  if (!key) throw new Error("the accepted upload answered no blob key");
  console.log(`within the limit (${small.length} bytes): 200`);
  console.log(`KEY ${key}`);
  console.log(`SHA256 ${createHash("sha256").update(small).digest("hex")}`);
  console.log(`ATTACHMENT ${JSON.stringify(answer)}`);
}

const sha256 = data => createHash("sha256").update(data).digest("hex");
const hmac = (key, data) => createHmac("sha256", key).update(data).digest();

/**
 * One signed S3 request (path-style): GET of the bucket (`key` undefined: ListObjectsV2 with `query`) or of one object
 * (returns the body), or with `method` PUT (`body`) or DELETE of one object (returns an empty buffer).
 */
async function s3Get([endpoint, bucket, accessKeyId], { key, query = "", method = "GET", body = Buffer.alloc(0) }) {
  const secret = process.env.IDEAPOT_S3_SECRET_ACCESS_KEY;
  if (!secret || !endpoint || !bucket || !accessKeyId) throw new Error("need the endpoint, bucket, access key id and IDEAPOT_S3_SECRET_ACCESS_KEY");
  const region = process.env.IDEAPOT_S3_REGION || "us-east-1";
  const url = new URL(endpoint);
  const amzDate = new Date().toISOString().replace(/[:-]|\.\d{3}/g, "");
  const day = amzDate.slice(0, 8);
  const payloadHash = sha256(body);
  const encode = value => encodeURIComponent(value).replace(/[!'()*]/g, c => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  const canonicalPath = key === undefined ? `/${bucket}` : `/${bucket}/${key.split("/").map(encode).join("/")}`;
  const headers = `host:${url.host}\nx-amz-content-sha256:${payloadHash}\nx-amz-date:${amzDate}\n`;
  const signed = "host;x-amz-content-sha256;x-amz-date";
  const canonical = [method, canonicalPath, query, headers, signed, payloadHash].join("\n");
  const scope = `${day}/${region}/s3/aws4_request`;
  const toSign = ["AWS4-HMAC-SHA256", amzDate, scope, sha256(canonical)].join("\n");
  const signingKey = hmac(hmac(hmac(hmac(`AWS4${secret}`, day), region), "s3"), "aws4_request");
  const authorization = `AWS4-HMAC-SHA256 Credential=${accessKeyId}/${scope}, SignedHeaders=${signed}, Signature=${createHmac("sha256", signingKey).update(toSign).digest("hex")}`;
  const send = url.protocol === "https:" ? httpsRequest : httpRequest;
  const ok = method === "DELETE" ? [200, 204] : [200];
  return new Promise((resolve, reject) => {
    const req = send(
      { host: url.hostname, port: url.port, method, path: query === "" ? canonicalPath : `${canonicalPath}?${query}`, timeout: 20_000, headers: { "x-amz-date": amzDate, "x-amz-content-sha256": payloadHash, "Content-Length": body.length, Authorization: authorization } },
      res => {
        const chunks = [];
        res.on("data", chunk => chunks.push(chunk));
        res.on("end", () => (ok.includes(res.statusCode) ? resolve(Buffer.concat(chunks)) : reject(new Error(`S3 ${method} answered ${res.statusCode}`))));
      },
    );
    req.on("timeout", () => req.destroy(new Error("request timeout")));
    req.on("error", reject);
    req.end(method === "PUT" ? body : undefined);
  });
}

/** One signed ListObjectsV2 (optionally under a prefix); returns the XML body. */
async function s3List(target, prefix) {
  const encode = value => encodeURIComponent(value).replace(/[!'()*]/g, c => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  const query = prefix === undefined ? "list-type=2" : `list-type=2&prefix=${encode(prefix)}`;
  const body = (await s3Get(target.slice(0, 3), { query })).toString("utf8");
  if (/<IsTruncated>true<\/IsTruncated>/.test(body)) throw new Error("the listing is truncated: more than one page of objects");
  return body;
}

async function s3Count(args) {
  console.log(((await s3List(args)).match(/<Key>/g) ?? []).length);
}

async function s3Has([endpoint, bucket, accessKeyId, key]) {
  if (!key) throw new Error("need the object key");
  const body = await s3List([endpoint, bucket, accessKeyId], key);
  const keys = [...body.matchAll(/<Key>([^<]*)<\/Key>/g)].map(match => match[1]);
  if (!keys.includes(key)) throw new Error("no object with that key in the bucket");
  console.log("present");
}

async function s3Sha256([endpoint, bucket, accessKeyId, key]) {
  if (!key) throw new Error("need the object key");
  console.log(sha256(await s3Get([endpoint, bucket, accessKeyId], { key })));
}

async function s3Keys(args) {
  for (const match of (await s3List(args)).matchAll(/<Key>([^<]*)<\/Key>/g)) console.log(match[1]);
}

// Recovery-record drill helpers (scripts/verify-pilot-backup.sh): they tamper with a REHEARSAL bucket on purpose.
/** Saves the object's bytes to <file> (mode 0600). */
async function s3Save([endpoint, bucket, accessKeyId, key, file]) {
  if (!key || !file) throw new Error("need the object key and an output file");
  writeFileSync(file, await s3Get([endpoint, bucket, accessKeyId], { key }), { mode: 0o600 });
  chmodSync(file, 0o600);
  console.log("saved");
}

/** Overwrites the object with its own bytes with one bit of the middle byte flipped; save the original first. */
async function s3Flip([endpoint, bucket, accessKeyId, key]) {
  if (!key) throw new Error("need the object key");
  const bytes = Buffer.from(await s3Get([endpoint, bucket, accessKeyId], { key }));
  if (bytes.length === 0) throw new Error("the object is empty");
  bytes[bytes.length >> 1] ^= 0x01;
  await s3Get([endpoint, bucket, accessKeyId], { key, method: "PUT", body: bytes });
  console.log("flipped one bit");
}

async function s3PutFile([endpoint, bucket, accessKeyId, key, file]) {
  if (!key || !file) throw new Error("need the object key and an input file");
  await s3Get([endpoint, bucket, accessKeyId], { key, method: "PUT", body: readFileSync(file) });
  console.log("put");
}

async function s3Delete([endpoint, bucket, accessKeyId, key]) {
  if (!key) throw new Error("need the object key");
  await s3Get([endpoint, bucket, accessKeyId], { key, method: "DELETE" });
  console.log("deleted");
}

const modes = {
  health, upload, login, status, "s3-count": s3Count, "s3-has": s3Has, "s3-sha256": s3Sha256, "s3-keys": s3Keys,
  "s3-save": s3Save, "s3-flip": s3Flip, "s3-put-file": s3PutFile, "s3-delete": s3Delete,
};
if (!(mode in modes)) {
  console.error("usage: node scripts/pilot-ops-client.mjs health|upload|login|status|s3-count|s3-has|s3-sha256|s3-keys|s3-save|s3-flip|s3-put-file|s3-delete ...");
  process.exit(2);
}
modes[mode](args).catch(error => {
  console.error(`pilot-ops-client ${mode}: ${error.message}`);
  process.exit(1);
});
