#!/bin/sh
# Fail if oxish-client has a crypto provider other than the vendored Graviola, or if
# Graviola does not resolve to the pinned patched copy.
set -eu

root_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
manifest=$root_dir/Cargo.toml
lock=$root_dir/Cargo.lock
vendor=$root_dir/crates/oxish-client/vendor
origin=$vendor/ORIGIN.md

providers='aws-lc|aws-lc-rs|aws-lc-sys|aws-lc-fips-sys|openssl|openssl-sys|openssl-src|boring|boring-sys|boringssl|libressl|ring|rustls|rustls-.*|native-tls|mbedtls|mbedtls-sys|wolfssl|wolfssl-sys|nss|nss-sys|gnutls|security-framework|security-framework-sys|schannel'
primitives='sha1|sha2|sha3|hmac|hkdf|aes|aes-gcm|chacha20|chacha20poly1305|poly1305|curve25519-dalek|ed25519-dalek|x25519-dalek|p256|p384|p521|ecdsa|rsa|ml-kem|pqcrypto.*|libcrux.*|subtle'

fail() { echo "check-ssh-crypto: $*" >&2; exit 1; }

scan_names() {
    pattern=$1
    awk -v re="^($pattern)\$" '$1 ~ re { print $1 }' | sort -u
}

for required in "$origin" "$vendor/LICENSE-APACHE" "$vendor/LICENSE-MIT" "$vendor/LICENSE-GRAVIOLA"; do
    [ -f "$required" ] || fail "missing vendored license or origin manifest: $required"
done

grep -q '^Revision: `[0-9a-f]\{40\}`$' "$origin" ||
    fail "origin manifest does not pin the ssh-build revision"

command -v cargo >/dev/null || fail "cargo not found"
cd "$root_dir"

graph=$(cargo tree --locked --manifest-path "$manifest" -p oxish-client --edges normal,build --target all --prefix none) ||
    fail "cannot resolve the oxish-client dependency graph"

hits=$(echo "$graph" | sed 's/ v[0-9].*$//' | scan_names "$providers|$primitives") || true
[ -z "$hits" ] || fail "prohibited crates in the oxish-client release graph: $(echo $hits)"

echo "$graph" | grep -q '^laputa-graviola v[^ ]* (.*crates/oxish-client/vendor/graviola)' ||
    fail "laputa-graviola does not resolve to the vendored copy"

stanza=$(sed -n '/^name = "laputa-graviola"$/,/^$/p' "$lock")
echo "$stanza" | grep -q '^version = "0\.4\.5"$' || fail "Cargo.lock does not pin laputa-graviola 0.4.5"
if echo "$stanza" | grep -q '^source = '; then
    fail "Cargo.lock still resolves laputa-graviola from a registry"
fi
if grep -Eq '^name = "(rustls-)?graviola"$' "$lock"; then
    fail "Cargo.lock holds a second copy of graviola or rustls-graviola"
fi

echo "ssh crypto graph ok: vendored laputa-graviola 0.4.5 is the only provider"
