#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
#
# From an empty machine to a payment in the simulated cell with one command: builds the programs,
# creates the cell with `walletctl`, starts it and pays once. Needs Rust, Docker and openssl.
#
#   wallet/scripts/cell/up.sh          serves until the input ends (Ctrl-D)
#   wallet/scripts/cell/up.sh once     ends after the payment
#
# The folder of the cell is new for every run and is removed at the end; CELL_FOLDER keeps it.
set -euo pipefail

root=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$root/wallet/backend"
for tool in cargo docker openssl; do
    command -v "$tool" >/dev/null || { echo "$tool is not installed" >&2; exit 1; }
done
cargo build --quiet --locked -p cell-sim -p walletctl -p staff-part -p people-part -p risk-part \
    -p engine-part
if [ -n "${CELL_FOLDER:-}" ]; then
    folder=$CELL_FOLDER
    mkdir -p "$folder"
else
    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
fi
"${CARGO_TARGET_DIR:-target}/debug/cell-sim" "${1:-up}" "$folder"
