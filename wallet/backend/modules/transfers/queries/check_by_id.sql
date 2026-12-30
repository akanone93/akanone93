-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.result, c.checked_name_ref, c.returned_name_ref, c.returned_hash, c.target_hash,
    c.name_hash, (extract(epoch FROM transaction_timestamp() - c.checked_at) * 1000)::bigint,
    to_char(c.checked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), c.payee_id
FROM transfer.name_check c WHERE c.id = $1
LIMIT 1
