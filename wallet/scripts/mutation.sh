#!/bin/sh
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
#
# Mutation test of one crate (VER-140): changes its code in one place at a time and counts the
# changes that no test finds. Works in a copy, so that the sources stay free to edit.
#
# Usage: mutation.sh <crate> <least percent found> [crate with more of its tests]…
# Needs cargo-mutants (ADR W-0013) and, for crates with a database, Docker.
set -eu
crate=${1:?the crate}
least=${2:-85}
shift
[ $# -eq 0 ] || shift
tests="--test-package $crate"
for other in "$@"; do tests="$tests --test-package $other"; done
root=$(cd "$(dirname "$0")/../.." && pwd)
place=${MUTATION_DIR:-"$root/wallet/backend/target/mutation"}
copy="$place/$crate/copy"
rm -rf "$place/$crate"
mkdir -p "$copy"
cd "$root"
# What git knows or would take; a file that is gone in the working tree is not copied.
git ls-files -co --exclude-standard wallet |
	while IFS= read -r file; do [ ! -f "$file" ] || printf '%s\n' "$file"; done |
	tar -cf - -T - | tar -xf - -C "$copy"
cd "$copy/wallet/backend"
# shellcheck disable=SC2086 # names of crates, one word each
CARGO_TARGET_DIR="$place/target" cargo mutants --in-place --no-shuffle --colors never \
	-p "$crate" $tests -o "$place/$crate" || [ $? -le 3 ]
out="$place/$crate/mutants.out"
count() { wc -l <"$out/$1.txt" | tr -d ' '; }
found=$(($(count caught) + $(count timeout)))
missed=$(count missed)
all=$((found + missed))
[ "$all" -gt 0 ] || { echo "$crate: nothing was changed"; exit 1; }
echo "$crate: $found of $all changes found, at least $least% wanted"
cat "$out/missed.txt"
[ $((found * 100)) -ge $((all * least)) ]
