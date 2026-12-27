#!/bin/bash
# Checks that Windows can load the exe at any address: check-exe.sh sotaUI.exe
# Windows picks a random address and corrects the listed places in the exe. In a 64-bit exe all of
# them are DIR64. A HIGHLOW entry damages the code instead, and the exe crashes when it starts.
# Wine always uses the same address, so it does not notice.
set -euo pipefail
list=$(x86_64-w64-mingw32-objdump -p "$1" | grep -E '^\s*reloc +[0-9]+ offset') || { echo "No corrections found in $1" >&2; exit 1; }
wrong=$(grep -cvE 'DIR64|ABSOLUTE' <<< "$list" || true)
echo "$(grep -c DIR64 <<< "$list") good corrections, $wrong wrong ones"
[ "$wrong" -eq 0 ]
