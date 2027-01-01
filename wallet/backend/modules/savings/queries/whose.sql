-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT party::text FROM (
    SELECT owner_party AS party FROM savings.goal WHERE id = $1
    UNION SELECT controller_party FROM savings.goal WHERE id = $1
    UNION SELECT owner_party FROM savings.deposit WHERE id = $1
    UNION SELECT holder_party FROM savings.policy WHERE id = $1
    UNION SELECT p.holder_party FROM savings.claim AS c
        JOIN savings.policy AS p ON p.id = c.policy_id WHERE c.id = $1
    UNION SELECT party_id FROM savings.member
        WHERE group_id = $1 AND state IN ('accepted', 'active', 'leaving')
) AS told WHERE party IS NOT NULL ORDER BY party LIMIT 100
