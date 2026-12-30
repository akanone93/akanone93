#!/bin/bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# check.sh "<crate> [options]" ...: tests of these crates, lints of the workspace, the
# generated files and the list of libraries. Shows only what is wrong; ends with `end`.
# Needs a running Docker daemon.
set -u
root=$(git rev-parse --show-toplevel)
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
export PATH="/usr/local/go/bin:$HOME/go/bin:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/.bun/bin:$PATH"
faults() { grep -E "^error|panicked|test result: F|FAILED|left:|right:|-->" -A5 | cut -c1-260 | head -40; }
cd "$root/wallet/backend" || exit 2
for crate in "$@"; do
	# The options of a crate stand in the same word.
	read -ra words <<<"$crate"
	echo "== ${words[0]}"
	cargo test -q --locked --no-fail-fast -p "${words[@]}" 2>&1 | faults
done
echo "== clippy"
cargo clippy -q --locked --workspace --all-targets --all-features -- -D warnings 2>&1 | faults
cd "$root" || exit 2
make wallet-registers-check wallet-fakes-check wallet-errors-rust-check 2>&1 | grep -E "^error|differ|stale|\*\*\*"
python3 -B wallet/supply-chain/check.py 2>&1 | tail -2
echo end
