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
// The session cookie, the password and the secret key are never printed.
import { createHash, createHmac } from "node:crypto";
import { readFileSync } from "node:fs";
import { request as httpRequest } from "node:http";
import { request as httpsRequest } from "node:https";

const [mode, ...args] = process.argv.slice(2);

/** One HTTPS request to the proxy at 127.0.0.1:<port>, verified against the root CA, under the name <host>. */
function secure({ port, ca, host, method, path, headers = {}, body }) {
  return new Promise((resolve, reject) => {
    const req = httpsRequest(
      { host: "127.0.0.1", port: Number(port), servername: host, ca: readFileSync(ca), method, path, headers: { Host: host, ...headers }, timeout: 20_000 },
      res => {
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

async function upload([port, ca, host, topic, which, maxBytes]) {
  const password = process.env.TRACER_OWNER_PASSWORD;
  if (!password || !topic || !["over", "within"].includes(which) || !/^\d+$/.test(maxBytes ?? "")) throw new Error("need TRACER_OWNER_PASSWORD, a topic id, over|within and the PDF byte limit");
  const origin = `https://${host}`;
  const form = new URLSearchParams({ handle: "tracer_owner", password }).toString();
  const login = await secure({
    port, ca, host, method: "POST", path: "/api/login", body: form,
    headers: { Origin: origin, "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(form) },
  });
  const cookie = [login.headers["set-cookie"] ?? []].flat().map(value => value.split(";")[0]).find(value => value.startsWith("ip_session="));
  if (!cookie) throw new Error(`login issued no session (status ${login.status})`);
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
  const small = pdf("within the limit");
  if (small.length > Number(maxBytes)) throw new Error(`the test PDF (${small.length} bytes) does not fit the limit ${maxBytes}`);
  const ok = await send("within-limit.pdf", small);
  if (ok.status !== 200) throw new Error(`the PDF within the limit was answered ${ok.status}: ${ok.text.trim()}`);
  const key = JSON.parse(ok.text)?.blob?.key;
  if (!key) throw new Error("the accepted upload answered no blob key");
  console.log(`within the limit (${small.length} bytes): 200`);
  console.log(`KEY ${key}`);
}

const sha256 = data => createHash("sha256").update(data).digest("hex");
const hmac = (key, data) => createHmac("sha256", key).update(data).digest();

/** One signed ListObjectsV2 (optionally under a prefix); returns the XML body. */
async function s3List([endpoint, bucket, accessKeyId], prefix) {
  const secret = process.env.IDEAPOT_S3_SECRET_ACCESS_KEY;
  if (!secret || !endpoint || !bucket || !accessKeyId) throw new Error("need the endpoint, bucket, access key id and IDEAPOT_S3_SECRET_ACCESS_KEY");
  const region = process.env.IDEAPOT_S3_REGION || "us-east-1";
  const url = new URL(endpoint);
  const amzDate = new Date().toISOString().replace(/[:-]|\.\d{3}/g, "");
  const day = amzDate.slice(0, 8);
  const payloadHash = sha256("");
  const canonicalPath = `/${bucket}`;
  const encode = value => encodeURIComponent(value).replace(/[!'()*]/g, c => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  const query = prefix === undefined ? "list-type=2" : `list-type=2&prefix=${encode(prefix)}`;
  const headers = `host:${url.host}\nx-amz-content-sha256:${payloadHash}\nx-amz-date:${amzDate}\n`;
  const signed = "host;x-amz-content-sha256;x-amz-date";
  const canonical = ["GET", canonicalPath, query, headers, signed, payloadHash].join("\n");
  const scope = `${day}/${region}/s3/aws4_request`;
  const toSign = ["AWS4-HMAC-SHA256", amzDate, scope, sha256(canonical)].join("\n");
  const signingKey = hmac(hmac(hmac(hmac(`AWS4${secret}`, day), region), "s3"), "aws4_request");
  const authorization = `AWS4-HMAC-SHA256 Credential=${accessKeyId}/${scope}, SignedHeaders=${signed}, Signature=${createHmac("sha256", signingKey).update(toSign).digest("hex")}`;
  const send = url.protocol === "https:" ? httpsRequest : httpRequest;
  const body = await new Promise((resolve, reject) => {
    const req = send(
      { host: url.hostname, port: url.port, method: "GET", path: `${canonicalPath}?${query}`, timeout: 20_000, headers: { "x-amz-date": amzDate, "x-amz-content-sha256": payloadHash, Authorization: authorization } },
      res => {
        const chunks = [];
        res.on("data", chunk => chunks.push(chunk));
        res.on("end", () => (res.statusCode === 200 ? resolve(Buffer.concat(chunks).toString("utf8")) : reject(new Error(`ListObjectsV2 answered ${res.statusCode}`))));
      },
    );
    req.on("timeout", () => req.destroy(new Error("request timeout")));
    req.on("error", reject);
    req.end();
  });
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

const modes = { health, upload, "s3-count": s3Count, "s3-has": s3Has };
if (!(mode in modes)) {
  console.error("usage: node scripts/pilot-ops-client.mjs health|upload|s3-count|s3-has ...");
  process.exit(2);
}
modes[mode](args).catch(error => {
  console.error(`pilot-ops-client ${mode}: ${error.message}`);
  process.exit(1);
});
