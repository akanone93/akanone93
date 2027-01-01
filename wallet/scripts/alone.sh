#!/bin/sh
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
#
# Runs every test of one crate alone, each in a process of its own, last one first (VER-003). A
# test that lives on what another one left behind fails here.
#
# Usage: alone.sh <crate>
set -eu
crate=${1:?the crate}
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root/wallet/backend"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo test --offline -p "$crate" --all-targets --no-run --message-format=json >"$work/built"
# One line for each test program: its path and the folder in which cargo would start it.
jq -r 'select(.reason == "compiler-artifact" and .profile.test and .executable != null)
	| [.executable, (.manifest_path | sub("/Cargo.toml$"; ""))] | @tsv' "$work/built" >"$work/programs"
[ -s "$work/programs" ] || { echo "$crate: no test program"; exit 1; }
ran=0
failed=0
tab=$(printf '\t')
while IFS="$tab" read -r program folder; do
	"$program" --list --format terse >"$work/list"
	sed -n 's/: test$//p' "$work/list" | sort -r >"$work/names"
	while IFS= read -r name; do
		ran=$((ran + 1))
		if ! (cd "$folder" && "$program" --exact "$name") >"$work/out" 2>&1 </dev/null; then
			failed=$((failed + 1))
			echo "fails alone: $name"
			cat "$work/out"
		fi
	done <"$work/names"
done <"$work/programs"
echo "$crate: $ran tests alone, $failed failed"
[ "$ran" -gt 0 ] && [ "$failed" -eq 0 ]
