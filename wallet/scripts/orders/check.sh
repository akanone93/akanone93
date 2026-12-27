#!/bin/bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# check.sh <crate>…: format, clippy and the tests of the crates, the test runs side by side. For the lead, after a merge.
cd "$(git rev-parse --show-toplevel)/wallet/backend" || exit 1
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
short() { grep -vE "^running|^$|^\.+|result: ok. 0 passed" | cut -c1-240 | head -20; }
P=(); for m in "$@"; do P+=(-p "$m"); done
cargo fmt --all --check | head -3
nice cargo clippy -q "${P[@]}" --all-targets --all-features --message-format short -- -D warnings 2>&1 | grep -E "error|warning" | cut -c1-240 | head -12
nice cargo test -q "${P[@]}" --all-features --no-run 2>&1 | grep -E "^error" | head -5
for m in "$@"; do (r=$(nice cargo test -q -p "$m" --all-features 2>&1 | short); echo "== $m
$r") & done; wait
