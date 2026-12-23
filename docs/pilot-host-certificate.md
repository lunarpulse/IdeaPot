# Pilot host name and certificate

Checklist and result record form for ticket 13.15. The pilot host's private-network name and the certificate chain and key
from the internal CA are pointed at by the pilot profile (ticket 13.2, [pilot-https.md](pilot-https.md)) and opened from a
participant browser.

This sheet is an **unfilled template**. Nothing here is a pass. The evidence is what was observed on the real host and in a
real browser, by an agent or by the operator, signed by the user once (see Who runs it): the product cannot verify it, and
the throwaway test CA and `pilot.test` checks of `scripts/verify-pilot.sh` are not evidence for the real host.

## Who runs it

- An agent may run and observe every machine step of this sheet: the read-only checks of section 2 and the browser
  confirmation of section 3. The operator may run them instead; the record says which with `run-by` (`agent` or
  `operator`).
- The user supplies first (see Before you start): access to the pilot host, the host name, the host certificate chain, the
  matching leaf private key (placed on the host by path, never pasted), the public root certificate, the bind address and
  the pilot test accounts. The CA's private key is never handed over.
- The user signs the record once: `user-signed` is an ISO date, not in the future. An agent never fills it. A record
  without it is complete as a run and is not a pass.
- A browser observation is made in a real browser engine the agent drives, with the internal CA in that browser's trust
  store and a pilot test account. An HTTP client is not a browser check.
- A rehearsal on a throwaway host does not count for the pilot host.

## Rules

- Never record a certificate, a chain, a private key, a password, a token, a session value or a cookie value, here or in the
  deployment record. Not even a fingerprint of the key. Record dates, yes/no answers and labels.
- Record what you observed, not what you expect. A field you did not observe stays `<operator>`.
- Keep the real host name, the certificate files and their directory out of the repository. The deployment record names the
  host (it is operations data); this sheet only says which class of name it is.
- A warning, a refused login or a cookie without `Secure` is a **fail**. Record it as it is; do not click through a warning to
  go on.
- Use a synthetic topic and a pilot test account. Do not open a real participant's topic for this check.

## 1. Before you start

- [ ] The user supplied: access to the pilot host, the host name, the host certificate chain, the matching leaf private key
  (placed on the host by path), the public root certificate, the bind address and the pilot test accounts. The CA's private
  key is not handed over.
- [ ] The pilot profile of 13.2 runs on the pilot host (`scripts/pilot-release.sh promote <tag>`,
  [pilot-operations.md](pilot-operations.md)).
- [ ] The host name resolves on the private network, from the participant device, to `IDEAPOT_PILOT_BIND`.
- [ ] The leaf certificate's subject alternative name contains that host name, its key usage allows `serverAuth`, and its
  lifetime is at most 398 days ([pilot-https.md](pilot-https.md), Certificate lifetime and renewal).
- [ ] `fullchain.pem` holds the leaf first, then the intermediate. `privkey.pem` is the leaf's key and is readable by the
  proxy and no one else (the proxy stops at start if a file is missing or unreadable, and nothing then listens). Both are
  in `IDEAPOT_PILOT_CERT_DIR`, outside the checkout.
- [ ] The internal root CA (`ca.pem`, root only) is installed as trusted on the participant device, from the operator over a
  trusted channel with its fingerprint compared ([pilot-https.md](pilot-https.md), Trusting the internal root CA).
- [ ] The names `IDEAPOT_PILOT_HOST`, `IDEAPOT_PILOT_CERT_DIR` and `IDEAPOT_PILOT_BIND` are set in the pilot's shell or
  `.env` (never committed). `IDEAPOT_PILOT_UPSTREAM` keeps its default `app:8080`.

## 2. Read-only checks on the pilot host

Run from the host, with the variables set. They print dates and answers, never the certificate text.

```bash
openssl x509 -noout -startdate -enddate -in "$IDEAPOT_PILOT_CERT_DIR/fullchain.pem"
openssl x509 -noout -checkhost "$IDEAPOT_PILOT_HOST" -in "$IDEAPOT_PILOT_CERT_DIR/fullchain.pem"
openssl s_client -connect "$IDEAPOT_PILOT_HOST":443 -servername "$IDEAPOT_PILOT_HOST" -CAfile ca.pem \
  -verify_hostname "$IDEAPOT_PILOT_HOST" -verify_return_error </dev/null 2>&1 | grep -E 'Verification|Verify return code'
openssl s_client -connect "$IDEAPOT_PILOT_HOST":443 -servername "$IDEAPOT_PILOT_HOST" </dev/null 2>/dev/null | openssl x509 -noout -enddate
```

- The first two read the first certificate in the file (the leaf): its not-before and not-after dates, and
  `Hostname … does match certificate` (the SAN covers the host).
- The third asks the running proxy, with the internal root as the only trust anchor: `Verify return code: 0 (ok)` means the
  chain is complete and in order and the name matches. Any other code is a fail; write its text in the form.
- The fourth is the check of [pilot-https.md](pilot-https.md): the date served must equal the date in the file. If they
  differ, reload the proxy as that document says and run it again.
- Do not run `openssl s_client -showcerts` or `cat` the key or the chain into the record.

## 3. Browser confirmation (real participant browser)

On a participant device that trusts the internal root CA, a browser you can name and version:

1. Open `https://<host name>/`. The address bar shows a secure connection and **no warning**.
2. Log in with a pilot test account. It works, with no second warning.
3. Create or open a synthetic topic. It opens.
4. In the browser's storage inspector (developer tools, Application or Storage, Cookies) read the `ip_session` cookie's
   attributes: `Secure` is set, `HttpOnly` is set, `SameSite` is `Strict`, `Path` is `/`. Write the attributes only, never the
   value.
5. From the host or the device, plain HTTP gets no page and no session: `curl -sS -m 5 -o /dev/null http://<host name>/`
   and `curl -sS -m 5 -o /dev/null http://<host name>:8080/` both fail to connect (nothing listens on 80, and the app port
   is not published). Answer yes for each only if the connection failed (refused, or no answer within 5 seconds); any
   HTTP status means it is a fail.

## 4. If a warning or a failure appears

Record which cause the browser names, never the certificate text, and fix it outside this sheet:

| What you see | Likely cause | What to record |
|---|---|---|
| Expired / not yet valid | The dates in section 2 | `expired` or `not-yet-valid` and the two dates |
| Name mismatch | SAN lacks the name, or you opened another name | `name-mismatch`, and whether SAN covers the host |
| Untrusted issuer | The root CA is not installed in that browser's store (Firefox and Linux Chrome use their own, see [pilot-https.md](pilot-https.md)) | `untrusted-issuer` |
| Incomplete chain | `fullchain.pem` lacks the intermediate or has it first | `incomplete-chain` |

After a fix, replace the files and reload the proxy per [pilot-https.md](pilot-https.md), and run the checks again. Keep the
failed record and add a new one; do not overwrite it.

## 5. Result record form

Fill one block per attempt. Copy it into the deployment record; this committed copy stays unfilled.

- Date (ISO `YYYY-MM-DD`): `<operator>`
- Run by (`agent` or `operator`): `<operator>`
- Operator (initials or pseudonym, or `none` when an agent ran it): `<operator>`
- Signed by the user on (ISO `YYYY-MM-DD`, filled by the user only, `user-signed`): `<user>`
- Host name class: `private-network name recorded in the deployment record`
- CA name label: `<operator>`
- Certificate not-before / not-after: `<operator>`
- SAN covers the host: `<yes|no>`
- Chain complete (`Verify return code: 0`): `<yes|no>`
- Served end date equals the file's: `<yes|no>`
- Browser and OS version: `<operator>`
- Trusted CA installed on the device: `<yes|no>`
- Certificate warning shown: `<yes|no>`
- Login ok: `<yes|no>`
- Synthetic topic opened: `<yes|no>`
- Cookie flags observed (`Secure`, `HttpOnly`, `SameSite`): `<operator>`
- Plain HTTP on 80 refused: `<yes|no>`
- App port 8080 refused: `<yes|no>`
- Result: `<pass|fail>`. A pass needs every yes/no above to be the passing answer and `Secure` observed.
- Linked follow-up (a failure and its fix, or `none`): `<operator>`

## 6. Where to record it

The deployment record of the pilot host, the one that holds the host name, the endpoint and bucket and the
release entries ([pilot-operations.md](pilot-operations.md), Release record and What the operator does (13.16)). It is kept
outside the repository, never committed. Write a pass there with the date and the values above.

Tickets 13.16 and 13.17 and 11.14 wait for this record: they use the real host. A certificate renewal or replacement later
is a rotation and goes in the `rotation-tls` step of [pilot-records.md](pilot-records.md), not here; this sheet is only the
first confirmation of the real host name and certificate.
