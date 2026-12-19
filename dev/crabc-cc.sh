#!/bin/sh
set -eu
resource=$(clang-23 -print-resource-dir)
exec clang-23 --target="${TARGET:?}" -nostdinc -isystem "${XSH_CRABC:?}/sysroot/usr/include" \
  -isystem "$resource/include" "$@"
