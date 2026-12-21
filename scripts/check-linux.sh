#!/usr/bin/env bash
set -euo pipefail
binary=$1
revision=$2
header=$(readelf -h "$binary")
grep -Fq 'ELF64' <<< "$header"
grep -Fq 'Advanced Micro Devices X86-64' <<< "$header"
if readelf -l "$binary" | grep -Fq 'INTERP'; then
  echo "Expected a statically linked Linux binary without PT_INTERP." >&2
  exit 1
fi
grep -aFq "$revision" "$binary"
grep -aFq 'id="pair-form"' "$binary"
grep -aEq "rustls-pure [0-9]+\." "$binary"
grep -aEq "x11rb [0-9]+\." "$binary"
grep -aEq "wayland-client [0-9]+\." "$binary"
if grep -aFq "schannel " "$binary"; then exit 1; fi
if grep -aFq 'MOCK ONLY:' "$binary"; then exit 1; fi
