#!/usr/bin/env bash
# Throwaway test PKI for the pilot HTTPS profile: root CA -> intermediate CA -> leaf for <host>. Needs only openssl.
#
# usage: scripts/pilot-test-ca.sh <out-dir> [host=pilot.test]
#
# Writes into <out-dir> (created if missing; it must not already contain privkey.pem):
#   ca.pem         the root CA certificate only (what a client trusts)
#   fullchain.pem  leaf + intermediate (what the proxy serves)
#   privkey.pem    the leaf's private key, mode 0600 (the proxy container reads it as root;
#                  a throwaway key valid for 7 days; never use this script for a real certificate)
# The CA keys and the intermediate live in a temporary directory inside <out-dir> (mode 0700) that is removed when the script ends.
# Pass a path under test-results/ (git-ignored): the output must never land in a tracked directory.
set -euo pipefail

usage() { echo "usage: $0 <out-dir> [host=pilot.test]" >&2; exit 2; }
(($# >= 1 && $# <= 2)) || usage
out=$1 host=${2:-pilot.test}
[[ $host =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]] || { echo "invalid host name: $host" >&2; exit 2; }
command -v openssl > /dev/null || { echo "openssl is required" >&2; exit 1; }
[[ ! -e $out/privkey.pem ]] || { echo "refusing to run: $out/privkey.pem already exists (remove the directory first)" >&2; exit 1; }
mkdir -p "$out"
out=$(cd "$out" && pwd -P)
work=$(mktemp -d "$out/work.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
days=7

ec_key() { openssl ecparam -name prime256v1 -genkey -noout -out "$1"; }

# Root CA.
ec_key "$work/root.key"
openssl req -new -x509 -key "$work/root.key" -sha256 -days "$days" -subj "/CN=IdeaPot pilot test root CA" \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" -out "$out/ca.pem"

# Intermediate CA, signed by the root, allowed to sign leaves only.
ec_key "$work/inter.key"
openssl req -new -key "$work/inter.key" -subj "/CN=IdeaPot pilot test intermediate CA" -out "$work/inter.csr"
printf 'basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign,cRLSign\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid\n' > "$work/inter.ext"
openssl x509 -req -in "$work/inter.csr" -CA "$out/ca.pem" -CAkey "$work/root.key" -CAserial "$work/root.srl" -CAcreateserial -sha256 -days "$days" \
  -extfile "$work/inter.ext" -out "$work/inter.pem"

# Leaf for the host, signed by the intermediate.
ec_key "$work/leaf.key"
openssl req -new -key "$work/leaf.key" -subj "/CN=$host" -out "$work/leaf.csr"
printf 'basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:%s\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid\n' "$host" > "$work/leaf.ext"
openssl x509 -req -in "$work/leaf.csr" -CA "$work/inter.pem" -CAkey "$work/inter.key" -CAserial "$work/inter.srl" -CAcreateserial -sha256 -days "$days" \
  -extfile "$work/leaf.ext" -out "$work/leaf.pem"

cat "$work/leaf.pem" "$work/inter.pem" > "$out/fullchain.pem"
install -m 0600 "$work/leaf.key" "$out/privkey.pem"
openssl verify -CAfile "$out/ca.pem" -untrusted "$work/inter.pem" -verify_hostname "$host" "$work/leaf.pem" > /dev/null
chmod 0644 "$out/ca.pem" "$out/fullchain.pem"

echo "ca:        $out/ca.pem"
echo "fullchain: $out/fullchain.pem"
echo "privkey:   $out/privkey.pem"
