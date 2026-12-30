-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.seq, h.field, h.old_value, h.source, h.actor,
    to_char(h.at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), h.evidence
FROM party.history AS h
WHERE h.party_id = $1 AND ($2::text IS NULL OR h.field = $2) AND h.seq < $3
ORDER BY h.seq DESC
LIMIT $4
