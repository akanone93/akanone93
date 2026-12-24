-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE report.run SET state = 'ready', lease_until = NULL, sha256 = $3, line_count = $4,
    size_bytes = $5, parts = $6, file_ref = $7,
    expires_at = timestamptz 'epoch' + $8::bigint * interval '1 millisecond',
    supersedes = $9, changed_lines = $10
WHERE id = $1 AND state = 'running' AND attempts = $2
