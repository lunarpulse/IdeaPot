# Pilot HTTPS profile

The pilot runs on a private network behind HTTPS with a certificate from an
internal certificate authority (CA). `docker-compose.pilot.yml` is a Compose
override that adds this to the normal stack:

- a Caddy reverse proxy (`proxy`) that terminates TLS from certificate files you
  provide and is the only application port that is published (443);
- `COOKIE_SECURE=true` on the app, fixed in the file (the `.env` value is not read),
  so the session cookie `ip_session` is `Secure`, `HttpOnly`, `SameSite=Strict`,
  `Path=/` and lasts 12 hours;
- no published port on `app` (8080 is not reachable from outside the Compose network).

It is for the pilot only. The demo deployment in the README stays plain HTTP on 8080.
Postgres keeps its loopback-only port 5432. No connector configuration is part of it.

## Launch

```bash
scripts/pilot-release.sh promote <tag>
```

`docker-compose.pilot.yml` runs a locally built, tagged image (`IDEAPOT_PILOT_IMAGE`) and never builds; it also
requires the S3 settings and the recovery record's (`IDEAPOT_RECOVERY_S3_*`, a separate bucket and key). The release script, those variables and the order of start are in
[pilot-operations.md](pilot-operations.md).

Settings (shell or `.env`; the first three have no default and Compose stops without them):

| Key | Meaning |
|---|---|
| `IDEAPOT_PILOT_HOST` | The DNS name participants open, for example `ideapot.example.internal`. It must be a name in the certificate. |
| `IDEAPOT_PILOT_CERT_DIR` | Absolute path of a directory with `fullchain.pem` (leaf certificate, then the intermediate) and `privkey.pem` (the leaf's key). Mounted read-only at `/certs`. |
| `IDEAPOT_PILOT_BIND` | The host's private-network address the proxy listens on, for example `10.0.0.12`. Required, with no default, so the proxy is never published on every interface by accident. The proxy always publishes host port 443 to container port 443. |
| `IDEAPOT_PILOT_UPSTREAM` | The app address behind the proxy. Default `app:8080`. |

The files are never part of the repository. If either file is missing or unreadable
the proxy stops at start and nothing listens.

The proxy sends the browser's `Host` header on unchanged: the server accepts a
state-changing request only when its `Origin` equals `Host`, so participants must use
the name in `IDEAPOT_PILOT_HOST` (and the port, if it is not 443).

## Trusting the internal root CA on a participant device

Get the root CA certificate (`ca.pem`, PEM, root only: never the private key or the
intermediate's key) from the operator and install it as a trusted root. Only
trust a root you received from the operator over a channel you trust, and check its
fingerprint with them (`openssl x509 -noout -fingerprint -sha256 -in ca.pem`).

- **macOS:** open `ca.pem` (Keychain Access opens). Add it to the *System* keychain,
  double-click it, expand *Trust* and set *When using this certificate* to *Always Trust*.
  Chrome and Safari use the system keychain.
- **Windows:** run `certmgr.msc` (or `certlm.msc` for all users), open *Trusted Root
  Certification Authorities* > *Certificates*, then *Action* > *All Tasks* > *Import*,
  pick `ca.pem` and finish. Chrome and Edge use the Windows store.
- **Linux, system store (Debian/Ubuntu):** copy it to
  `/usr/local/share/ca-certificates/ideapot-pilot-ca.crt` and run
  `sudo update-ca-certificates`. (Fedora: `/etc/pki/ca-trust/source/anchors/` and
  `sudo update-ca-trust`.)
- **Chrome and Chromium on Linux (NSS database):** they read `~/.pki/nssdb`, not the
  system store: `certutil -d sql:$HOME/.pki/nssdb -A -t C,, -n ideapot-pilot-ca -i ca.pem`
  (`certutil` is in `libnss3-tools`), or *Settings* > *Privacy and security* >
  *Security* > *Manage certificates* > *Authorities* > *Import*.
- **Firefox (all systems):** *Settings* > *Privacy & Security* > *Certificates* >
  *View Certificates* > *Authorities* > *Import*, pick `ca.pem` and tick *Trust this CA
  to identify websites*. (Or set `security.enterprise_roots.enabled` to `true` to use the
  system store.)

Restart the browser, open `https://<IDEAPOT_PILOT_HOST>/` and check that the address bar
shows a secure connection with no warning.

## Certificate lifetime and renewal

- Issue the leaf certificate for at most **398 days**; browsers distrust longer ones.
  Its subject alternative name must contain `IDEAPOT_PILOT_HOST`, and its key usage
  must allow `serverAuth`.
- Renew **30 days before expiry**: issue a new leaf from the internal CA, replace
  `fullchain.pem` and `privkey.pem` in `IDEAPOT_PILOT_CERT_DIR` (write both, then reload),
  and reload the proxy without a restart. The Caddyfile is unchanged and the certificate
  files are loaded manually, so Caddy only re-reads them when the reload is forced:

  ```bash
  scripts/pilot-release.sh compose exec proxy caddy reload --force --config /etc/caddy/Caddyfile
  ```

  Participants need nothing as long as the root CA is unchanged.
  With the pilot CA (`scripts/pilot-ca.sh`), issue the new leaf into a new directory
  (`scripts/pilot-ca.sh leaf <ca-dir> <host> <new-dir>`) and copy its two files over the old ones.
- Check the expiry of the file and of what is really served (after a reload the two must agree):

  ```bash
  openssl x509 -enddate -noout -in "$IDEAPOT_PILOT_CERT_DIR/fullchain.pem"
  openssl s_client -connect <host>:443 -servername <host> </dev/null 2>/dev/null | openssl x509 -noout -enddate
  ```

  (`openssl x509` reads the first certificate in the file: the leaf. The second command
  asks the running proxy; use the pilot host name for `<host>`.)

## What is deliberately absent

- **Port 80:** nothing listens, so a plain-HTTP login attempt is refused by the
  connection and no session cookie is ever issued over HTTP.
- **HTTP to HTTPS redirect:** it would need port 80, and a redirect only helps after a
  first insecure request.
- **HSTS:** a private internal-CA site; a mistaken pin would lock browsers out until it
  expires.
- **Custom forwarding headers:** none are configured. Caddy's `reverse_proxy` adds
  `X-Forwarded-For`, `X-Forwarded-Host` and `X-Forwarded-Proto` to upstream requests by
  default; the server reads none of them (its Origin check compares `Origin` with `Host`
  only), so they have no effect.
- **Automatic certificates (ACME):** `auto_https off`; the certificate comes only from the
  files you provide.
- **Compression and caching in the proxy:** the app does no compression and its
  responses are per user.

## Streaming

`config/pilot/Caddyfile` sets `flush_interval -1`: every write from the app is passed
on at once. The progress frames of a long model call and the live-update event stream
(`/api/events`, with a 15 second keepalive) arrive as the app sends them, over HTTP/1.1
and HTTP/2. No body-size or stream-duration limit is set in the proxy: uploads are
bounded by the app (`config/input-budget.json`), and a model call can be silent for up
to the adapter's 60 second timeout.

## Checking the profile

`scripts/verify-pilot.sh <worktree> <evidence-dir>` builds a throwaway test CA
(`scripts/pilot-test-ca.sh`), brings up the e2e stack behind the proxy under the name
`pilot.test`, and checks that the effective configuration publishes one application
port (443) and has no connector variable on `app`, `proxy` or the test stack's app, that a
proxy missing `fullchain.pem` or `privkey.pem` stops with Caddy's missing-file message, the
cookie attributes, topic access, logout revocation, streaming, the Origin check and live
updates over HTTPS in a browser that trusts only the test CA, that the running stack
publishes no port other than the proxy's (so nothing on 80 or 8080), and from the host
that a plain-HTTP login to the TLS port gets no session cookie. See the README, "Pilot
HTTPS profile".

The check uses a test CA and the name `pilot.test`. Confirming the real host name,
the real certificate and a participant's browser is ticket 13.15.
