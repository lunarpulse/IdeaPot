// Host-side probes of the pilot proxy (scripts/verify-pilot.sh). No dependencies.
//
// usage: node scripts/pilot-probe.mjs <port> <root-ca.pem> [host=pilot.test]
//
// 1. TLS to 127.0.0.1:<port> with servername <host> and the root CA: the chain validates (authorized).
// 2. The same connection without that CA is rejected for an untrusted chain.
// 3. A plain-HTTP login POST to the TLS port is answered with 400 or reset, and gets no ip_session cookie.
//    (Caddy answers an HTTP request on an HTTPS port with 400; Node reports a closed connection as ECONNRESET.)
//    Other host ports are not probed here: other listeners on a workstation must not fail the gate; the runtime
//    published-ports check in verify-pilot.sh covers 80 and 8080.
// Exit 0 when every probe holds, 1 with a message per failed probe.
import { readFileSync } from "node:fs";
import { request } from "node:http";
import { connect } from "node:tls";

const [port, caPath, host = "pilot.test"] = process.argv.slice(2);
if (!/^\d+$/.test(port ?? "") || !caPath) {
  console.error("usage: node scripts/pilot-probe.mjs <port> <root-ca.pem> [host]");
  process.exit(2);
}
if (process.env.NODE_EXTRA_CA_CERTS) {
  console.error("pilot-probe: unset NODE_EXTRA_CA_CERTS: the no-CA probe needs Node's default trust store");
  process.exit(2);
}

const failures = [];
const check = (ok, message) => {
  console.log(`${ok ? "ok  " : "FAIL"} ${message}`);
  if (!ok) failures.push(message);
};

const tlsProbe = options =>
  new Promise(resolve => {
    const socket = connect({ host: "127.0.0.1", port: Number(port), servername: host, rejectUnauthorized: true, timeout: 10_000, ...options });
    socket.on("secureConnect", () => {
      const chain = [];
      for (let cert = socket.getPeerCertificate(true); cert && !chain.includes(cert.fingerprint256); cert = cert.issuerCertificate) chain.push(cert.fingerprint256);
      const result = { authorized: socket.authorized, protocol: socket.getProtocol(), chain: chain.length };
      socket.end();
      resolve(result);
    });
    socket.on("timeout", () => socket.destroy(new Error("timeout")));
    socket.on("error", error => resolve({ error: error.code ?? error.message }));
  });

const plainPost = targetPort =>
  new Promise(resolve => {
    const body = "handle=tracer_owner&password=not-a-real-password";
    const req = request(
      { host: "127.0.0.1", port: targetPort, path: "/api/login", method: "POST", timeout: 10_000, headers: { Host: host, Origin: `http://${host}`, "Content-Type": "application/x-www-form-urlencoded", "Content-Length": Buffer.byteLength(body) } },
      res => {
        res.resume();
        resolve({ status: res.statusCode, cookies: res.headers["set-cookie"] ?? [] });
      },
    );
    req.on("timeout", () => req.destroy(new Error("timeout")));
    req.on("error", error => resolve({ error: error.code ?? error.message }));
    req.end(body);
  });

const noSessionCookie = result => !(result.cookies ?? []).some(header => header.startsWith("ip_session="));

const trusted = await tlsProbe({ ca: readFileSync(caPath) });
check(trusted.error === undefined && trusted.authorized === true, `TLS on ${port} validates against the root CA (${trusted.error ?? `${trusted.protocol}, chain of ${trusted.chain}`})`);
check(trusted.chain >= 2, "the server sends the leaf and its intermediate");

const untrusted = await tlsProbe({});
check(
  /^(UNABLE_TO_VERIFY_LEAF_SIGNATURE|SELF_SIGNED_CERT_IN_CHAIN|UNABLE_TO_GET_ISSUER_CERT(_LOCALLY)?)$/.test(untrusted.error ?? ""),
  `TLS on ${port} without the root CA is rejected (${untrusted.error ?? "connected"})`,
);

const onTlsPort = await plainPost(Number(port));
check(noSessionCookie(onTlsPort), `plain HTTP login to the TLS port ${port} gets no ip_session cookie (${onTlsPort.error ?? onTlsPort.status})`);
check(
  onTlsPort.status === 400 || ["ECONNRESET", "ECONNREFUSED", "EPIPE"].includes(onTlsPort.error),
  `plain HTTP login to the TLS port ${port} is answered with 400 or reset (${onTlsPort.error ?? onTlsPort.status})`,
);

if (failures.length > 0) {
  console.error(`pilot-probe: ${failures.length} probe(s) failed`);
  process.exit(1);
}
console.log("pilot-probe: all probes hold");
