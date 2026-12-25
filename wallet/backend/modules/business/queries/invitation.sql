-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.party_id, m.rights::text, m.administer FROM business.member m
JOIN business.account a ON a.id = m.account_id
WHERE m.account_id = $1 AND m.party_id = $2 AND m.state = 'invited'
    AND m.invited_until > transaction_timestamp() AND a.state = 'active'
LIMIT 1
