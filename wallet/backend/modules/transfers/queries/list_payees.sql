-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.kind, p.state, p.saved, p.masked, p.bank_code, p.nickname_ref, p.target_party_id,
    p.target_wallet_id, p.external_ref, p.last_check_id::text,
    (SELECT c.result FROM transfer.name_check c WHERE c.id = p.last_check_id),
    p.payment_count, p.etag, encode(p.value_hash, 'hex'),
    concat_ws(' ', to_char(p.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        to_char(p.first_paid_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
        to_char(p.last_paid_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))
FROM transfer.payee p WHERE p.owner_party_id = $1 AND p.state <> 'removed' AND p.id > $2
    AND CASE WHEN $3 THEN p.payment_count > 0 ELSE p.saved END
ORDER BY p.id LIMIT $4
