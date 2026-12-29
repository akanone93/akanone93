#!/bin/bash
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# t.sh <crate> [test filter]: tests of one crate, only faults are printed. t.sh -f <crate>: format, clippy and tests, before a commit. Run it in the workspace folder.
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2; full=; [ "$1" = -f ] && { full=1; shift; }; c=$1; shift
if [ -n "$full" ]; then PATH="$HOME/go/bin:$PATH"; (cd ../proto && for f in $(git diff --name-only --relative "$(git merge-base HEAD claude/cool-cerf-suik3f 2>/dev/null || echo HEAD)" -- . | grep '\.proto$'); do [ -f "$f" ] && buf format -w "$f"; done) 2>&1 | head -3; fi
if [ -n "$full" ]; then cargo fmt -p $c 2>&1 | head -5; nice cargo clippy -q -p $c --all-targets --all-features --message-format short -- -D warnings 2>&1 | grep -E "error|warning" | cut -c1-260 | head -25; fi
nice cargo test -q -p $c --all-features "$@" 2>&1 | grep -vE "^running|^$|^\.+|test result: ok. 0 passed" | cut -c1-300 | head -60
