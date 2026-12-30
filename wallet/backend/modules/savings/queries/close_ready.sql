-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT g.wallet_id::text FROM savings."group" AS g
WHERE g.id = $1 AND g.state = 'closing' AND g.wallet_id IS NOT NULL
    AND savings.free_funds(g.id) = 0
    AND NOT EXISTS (SELECT FROM savings.member AS m WHERE m.group_id = g.id AND m.held > 0)
    AND NOT EXISTS (SELECT FROM savings.group_request AS r
        WHERE r.group_id = g.id AND r.state IN ('approving', 'executing'))
LIMIT 1
