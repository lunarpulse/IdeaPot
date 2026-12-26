#!/usr/bin/env bash
# The pilot's private CA: root -> intermediate -> leaf, for names under one private domain only. Needs openssl.
#
# usage: scripts/pilot-ca.sh init <ca-dir> <domain>             create the root and intermediate CA (once)
#        scripts/pilot-ca.sh leaf <ca-dir> <host> <out-dir>     issue a server certificate for <host> under the domain
#
# <ca-dir> (mode 0700) gets ca.pem (the root certificate, the only file participants get), root.key, inter.pem and
# inter.key. root.key is needed only by `init`: move it to offline storage afterwards. `leaf` needs the intermediate only.
# <out-dir> gets fullchain.pem (leaf, then intermediate) and privkey.pem, the two files of IDEAPOT_PILOT_CERT_DIR.
# Both CA certificates carry name constraints: a client that trusts ca.pem accepts no certificate from this CA for a name
# outside <domain>, and none for an IP address. Neither directory may be inside a git work tree. Throwaway test PKI is
# scripts/pilot-test-ca.sh.
set -euo pipefail

# The intermediate must outlive a whole leaf at each yearly renewal: with these values the second renewal still fits.
root_days=1825 inter_days=1095 leaf_days=397

die() { echo "pilot-ca: $*" >&2; exit 1; }
usage() { echo "usage: $0 init <ca-dir> <domain> | leaf <ca-dir> <host> <out-dir>" >&2; exit 2; }
name_ok() { [[ $1 =~ ^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z0-9]([a-z0-9-]*[a-z0-9])?$ ]]; }
new_key() { openssl ecparam -name prime256v1 -genkey -noout -out "$1"; }
serial() { printf '0x%s' "$(openssl rand -hex 16)"; }

# private_dir <dir>: create it with mode 0700 and refuse a git work tree; prints the physical path.
private_dir() {
  local dir
  mkdir -p "$1" && dir=$(cd "$1" && pwd -P) || die "cannot use $1"
  ! git -C "$dir" rev-parse --is-inside-work-tree > /dev/null 2>&1 || die "$dir is inside a git work tree; keys never go there"
  chmod 0700 "$dir"
  printf '%s' "$dir"
}

cmd_init() {
  local ca domain=$2 constraints
  name_ok "$domain" || die "domain must be a lower-case DNS name with at least two labels: $domain"
  ca=$(private_dir "$1")
  [[ ! -e $ca/ca.pem && ! -e $ca/root.key && ! -e $ca/inter.key ]] || die "$ca already holds a CA; participants trust it, so it is not replaced"
  work=$(mktemp -d "$ca/work.XXXXXX")
  trap 'rm -rf -- "$work"' EXIT
  constraints="nameConstraints=critical,permitted;DNS:$domain,excluded;IP:0.0.0.0/0.0.0.0,excluded;IP:0:0:0:0:0:0:0:0/0:0:0:0:0:0:0:0"

  new_key "$ca/root.key"
  openssl req -new -x509 -key "$ca/root.key" -sha256 -days "$root_days" -subj "/O=IdeaPot/CN=IdeaPot pilot root CA ($domain)" \
    -set_serial "$(serial)" -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign" \
    -addext "$constraints" -out "$ca/ca.pem"

  new_key "$ca/inter.key"
  openssl req -new -key "$ca/inter.key" -subj "/O=IdeaPot/CN=IdeaPot pilot intermediate CA ($domain)" -out "$work/inter.csr"
  printf '%s\n' "basicConstraints=critical,CA:TRUE,pathlen:0" "keyUsage=critical,keyCertSign,cRLSign" "extendedKeyUsage=serverAuth" \
    "$constraints" "subjectKeyIdentifier=hash" "authorityKeyIdentifier=keyid" > "$work/inter.ext"
  openssl x509 -req -in "$work/inter.csr" -CA "$ca/ca.pem" -CAkey "$ca/root.key" -set_serial "$(serial)" -sha256 \
    -days "$inter_days" -extfile "$work/inter.ext" -out "$ca/inter.pem" 2> /dev/null
  openssl verify -CAfile "$ca/ca.pem" "$ca/inter.pem" > /dev/null
  chmod 0600 "$ca/root.key" "$ca/inter.key"
  chmod 0644 "$ca/ca.pem" "$ca/inter.pem"
  printf '%s\n' "$domain" > "$ca/domain"

  echo "ca certificate (for participants): $ca/ca.pem"
  echo "root key (move to offline storage): $ca/root.key"
}

cmd_leaf() {
  local ca host=$2 out domain
  [[ -f $1/inter.key && -f $1/inter.pem && -f $1/ca.pem && -f $1/domain ]] || die "$1 holds no CA (run init first)"
  ca=$(cd "$1" && pwd -P)
  domain=$(< "$ca/domain")
  name_ok "$host" && [[ $host == "$domain" || $host == *".$domain" ]] || die "$host is not a name under $domain"
  openssl x509 -checkend $((leaf_days * 86400)) -noout -in "$ca/inter.pem" > /dev/null \
    || die "the intermediate expires within $leaf_days days; make a new CA and give participants its ca.pem"
  out=$(private_dir "$3")
  [[ ! -e $out/privkey.pem && ! -e $out/fullchain.pem ]] || die "$out already holds a certificate; issue into a new directory"
  work=$(mktemp -d "$out/work.XXXXXX")
  trap 'rm -rf -- "$work"' EXIT

  new_key "$work/leaf.key"
  openssl req -new -key "$work/leaf.key" -subj "/O=IdeaPot/CN=$host" -out "$work/leaf.csr"
  printf '%s\n' "basicConstraints=critical,CA:FALSE" "keyUsage=critical,digitalSignature" "extendedKeyUsage=serverAuth" \
    "subjectAltName=DNS:$host" "subjectKeyIdentifier=hash" "authorityKeyIdentifier=keyid" > "$work/leaf.ext"
  openssl x509 -req -in "$work/leaf.csr" -CA "$ca/inter.pem" -CAkey "$ca/inter.key" -set_serial "$(serial)" -sha256 \
    -days "$leaf_days" -extfile "$work/leaf.ext" -out "$work/leaf.pem" 2> /dev/null
  openssl verify -CAfile "$ca/ca.pem" -untrusted "$ca/inter.pem" -verify_hostname "$host" -purpose sslserver "$work/leaf.pem" > /dev/null

  cat "$work/leaf.pem" "$ca/inter.pem" > "$out/fullchain.pem"
  install -m 0600 "$work/leaf.key" "$out/privkey.pem"
  chmod 0644 "$out/fullchain.pem"
  echo "certificate directory for $host: $out"
  openssl x509 -noout -enddate -in "$out/fullchain.pem"
}

command -v openssl > /dev/null || die "openssl is required"
umask 077
case ${1:-} in
  init) (($# == 3)) || usage; cmd_init "$2" "$3" ;;
  leaf) (($# == 4)) || usage; cmd_leaf "$2" "$3" "$4" ;;
  *) usage ;;
esac
