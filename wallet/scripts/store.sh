#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
#
# The own store of libraries (SCR-105).
#
#   store.sh fill                    bring every version of the Cargo.lock files
#                                    below wallet/ into wallet/.store
#   store.sh build <folder> <cargo arguments>
#                                    run cargo in a workspace with the store as
#                                    the only source and without a network
#
# `build` keeps its own cargo home and output below wallet/.store, so the normal
# build of a person stays as it is.
set -euo pipefail

wallet=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
store="$wallet/.store"

# Prints how to use the script and ends with an error.
usage() {
	echo "usage: store.sh fill | store.sh build <folder> <cargo arguments>" >&2
	exit 2
}

# Runs a command in a network namespace that holds no connection.
without_network() {
	if unshare -rn true 2>/dev/null; then
		unshare -rn "$@"
	elif [ "${WALLET_STORE_NETWORK:-}" = unprotected ]; then
		echo "! this machine cannot cut off the network; cargo itself stays offline" >&2
		"$@"
	else
		echo "✗ this machine cannot cut off the network (unshare); a build with a" >&2
		echo "  connection is not allowed. For a trial set WALLET_STORE_NETWORK=unprotected" >&2
		exit 1
	fi
}

build() {
	local folder
	folder=$(cd "$1" && pwd)
	shift
	[ -d "$store/crates/index" ] || {
		echo "✗ the store is empty; run store.sh fill" >&2
		exit 1
	}
	mkdir -p "$store/home"
	cd "$folder"
	CARGO_HOME="$store/home" CARGO_TARGET_DIR="$store/target/$(basename "$folder")" \
		without_network cargo \
		--config 'source.crates-io.replace-with="wallet-store"' \
		--config "source.wallet-store.local-registry=\"$store/crates\"" \
		--offline --locked "$@"
}

case "${1:-}" in
fill)
	[ $# -eq 1 ] || usage
	exec python3 -B "$wallet/supply-chain/store.py" fill
	;;
build)
	[ $# -ge 3 ] || usage
	shift
	build "$@"
	;;
*) usage ;;
esac
