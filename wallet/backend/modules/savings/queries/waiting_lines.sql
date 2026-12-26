-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('party', l.party_id, 'amount', l.amount,
    'group', g.id, 'wallet', g.wallet_id, 'currency', g.currency,
    'approvals', coalesce((SELECT jsonb_agg(jsonb_build_array(d.party_id, d.approval_id)
            ORDER BY d.party_id)
        FROM savings.decision AS d WHERE d.request_id = r.id AND d.approve), '[]'))::text
FROM savings.group_line AS l
JOIN savings.group_request AS r ON r.id = l.request_id
JOIN savings."group" AS g ON g.id = r.group_id
WHERE l.request_id = $1 AND l.state = 'waiting'
ORDER BY l.party_id LIMIT 100
