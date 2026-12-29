#!/bin/sh
# This adapter is only the producer's Cargo workspace wrapper. The Forge
# outer wrapper supplies the real compiler and its final arguments.
set -eu
capture=${XSH_KIT_CAPTURE:?missing capture path}
previous=''
selected=0
for arg do
  if [ "$previous" = --crate-name ] && [ "$arg" = native_program ]; then selected=1; fi
  previous=$arg
done
if [ "$selected" = 1 ]; then
  case "$capture" in /*) ;; *) exit 2 ;; esac
  [ "${CARGO_PKG_VERSION:-}" = 0.0.1 ] || exit 2
  # A newline-delimited argv is lossless for the admitted path/argv domain.
  # No environment values or shell interpretation enter the receipt.
  for arg do
    case "$arg" in ''|*'
'*) echo 'native-kit: unsupported empty or newline argv' >&2; exit 2 ;; esac
  done
  (umask 077; set -C; printf '%s\n' "$@" > "$capture")
fi
exec "$@"
