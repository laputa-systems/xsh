#!/bin/sh
exec clang-23 --target="${TARGET:?}" -nostdinc -isystem "${XSH_CRABC:?}/sysroot/usr/include" \
  -isystem "$(clang-23 -print-resource-dir)/include" "$@"
