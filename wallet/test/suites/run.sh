#!/bin/bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# run.sh <suite> <command...>: runs one suite and fails it past its limit (VER-133).
set -u
[ $# -ge 2 ] || { echo "usage: run.sh <suite> <command...>" >&2; exit 2; }
suite=$1; shift
limit=$(awk -v s="$suite" '$1 == s { print $2 }' "$(dirname "$0")/limits.txt")
case $limit in
'' | *[!0-9]*) echo "run.sh: no limit for suite $suite" >&2; exit 2 ;;
esac
start=$SECONDS
timeout --kill-after=10 "$limit" "$@"
status=$?
if [ $((SECONDS - start)) -ge "$limit" ]; then
	echo "run.sh: suite $suite passed its limit of $limit s" >&2
	exit 124
fi
exit $status
