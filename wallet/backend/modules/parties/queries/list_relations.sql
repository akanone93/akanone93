-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.kind, r.from_ref, r.to_ref, array_to_string(r.rights, ' '), r.state,
    to_char(r.valid_from AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    to_char(r.valid_to AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    r.end_reason, r.evidence IS NOT NULL, r.help_currency, r.help_most,
    coalesce(array_to_string(r.help_payees, ' '), '')
FROM party.relation AS r
WHERE (r.from_ref = $1 OR r.to_ref = $1) AND ($2::text IS NULL OR r.state = $2) AND r.id > $3
ORDER BY r.id
LIMIT $4
