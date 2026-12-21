#!/usr/bin/env bash
set -euo pipefail
binary=$1
revision=$2
objdump -f "$binary" | grep -F 'pei-x86-64'
grep -aFq "$revision" "$binary"
grep -aFq 'id="pair-form"' "$binary"
grep -aEq "schannel [0-9]+\." "$binary"
if grep -aFq "rustls-pure " "$binary"; then exit 1; fi
if grep -aFq 'MOCK ONLY:' "$binary"; then exit 1; fi
imports=$(objdump -p "$binary" | awk '/DLL Name:/ {print tolower($3)}')
echo "$imports"
grep -qx 'user32.dll' <<< "$imports"
grep -qx 'secur32.dll' <<< "$imports"
if grep -Ev '^(api-ms-win-[a-z0-9-]+|kernel32|ntdll|msvcrt|advapi32|user32|ws2_32|iphlpapi|bcrypt(primitives)?|ncrypt|crypt32|secur32|winhttp)\.dll$' <<< "$imports"; then
  echo "Unexpected DLL dependency." >&2
  exit 1
fi
