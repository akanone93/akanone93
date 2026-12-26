-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id::text, r.receiver_key, r.currency, r.every, r.usual_amount, r.last_date::text,
    r.next_date::text, r.state, r.account_id
FROM insight.recurring AS r WHERE r.party_id = $1
ORDER BY r.receiver_key, r.currency, r.every LIMIT 200
