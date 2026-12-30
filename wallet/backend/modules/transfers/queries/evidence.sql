-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id::text, c.payee_id, c.party_id, c.result, c.checked_name_ref, c.returned_name_ref,
    to_char(c.checked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), to_char(d.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    d.confirmed, d.quote_id, l.movement_id
FROM transfer.movement_link l
JOIN transfer.prepared d ON d.quote_id = l.quote_id
JOIN transfer.name_check c ON c.id = d.check_id
WHERE l.movement_id = $1
LIMIT 100
