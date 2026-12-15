#!/bin/sh
set -eu
fail() { printf 'pinned-launch: %s\n' "$*" >&2; exit 1; }
[ "$#" -ge 2 ] || fail 'expected LOCK PRODUCT [ARGS...]'
lock=$1
product=$2
shift 2
read -r size digest extra < "$lock" || fail 'unreadable runtime lock'
[ -z "$extra" ] || fail 'invalid runtime lock record'
case "$size" in ''|0|0*|*[!0-9]*) fail 'invalid runtime size' ;; esac
[ "${#digest}" -eq 64 ] || fail 'invalid runtime SHA-256'
case "$digest" in *[!0-9a-f]*) fail 'invalid runtime SHA-256' ;; esac
if command -v sha256sum >/dev/null 2>&1; then
    checksum() { sha256sum < "$1"; }
else
    checksum() { shasum -a 256 < "$1"; }
fi
verify() {
    actual=$(wc -c < "$1") || return 1
    [ "$((actual + 0))" = "$size" ] || return 1
    sum=$(checksum "$1") || return 1
    [ "${sum%% *}" = "$digest" ]
}
[ ! -L "$product" ] && [ -f "$product" ] && [ -x "$product" ] || fail "missing pinned runtime: $product"
verify "$product" || fail "corrupt pinned runtime: $product"
exec "$product" "$@"
