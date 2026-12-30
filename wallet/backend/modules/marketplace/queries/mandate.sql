-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.party_id, m.partner_id, m.approval_ref, m.currency, m.max_per_charge,
    m.max_per_period, m.period, m.state = 'active' AND m.valid_to > transaction_timestamp(),
    to_char(m.valid_to AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), p.shop_id,
    p.fee_code
FROM market.mandate AS m JOIN market.partner AS p ON p.id = m.partner_id
WHERE m.id = $1
LIMIT 1
