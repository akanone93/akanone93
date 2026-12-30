#!/bin/sh
# SPDX-FileCopyrightText: 2026 Plux contributors
# SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
# api.sh <crate folder>...: public items with their first doc line, in place of reading the sources
for d in "$@"; do echo "== $d"; grep -rhnE -B1 "^\s*pub (async |const )?(fn|struct|enum|trait|type)|^\s*(async )?fn .*&(mut )?self.*;$" "$d/src" --include=*.rs --exclude-dir=interface --exclude-dir=tests | grep -vE "^--$|#\[|pub\(crate\)" | sed -E 's/^[0-9]+[:-]\s*//; s/ \{$//' | cut -c1-170; done
