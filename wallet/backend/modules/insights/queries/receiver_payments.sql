-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.receiver_key, e.currency, e.booked_on::text, e.amount, e.account_id
FROM insight.entry AS e
WHERE e.party_id = $1 AND e.receiver_key = ANY($2) AND e.direction = 'out' AND e.state = 2
    AND e.kind = 'plain' AND e.booked_on >= $3::text::date
ORDER BY e.receiver_key, e.currency, e.booked_on DESC, e.entry_id LIMIT $4
