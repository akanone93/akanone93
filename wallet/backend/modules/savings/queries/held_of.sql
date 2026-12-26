-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('kind', x.kind, 'id', x.id)::text FROM (
    SELECT 'deposit' AS kind, d.id::text AS id FROM savings.deposit AS d
    WHERE d.owner_party = $1 AND d.state IN ('opening', 'open', 'closing', 'matured')
    UNION ALL
    SELECT 'group', m.group_id::text FROM savings.member AS m
    WHERE m.party_id = $1 AND (m.state IN ('accepted', 'active', 'leaving')
        OR EXISTS (SELECT FROM savings.group_due AS d WHERE d.group_id = m.group_id
            AND d.party_id = m.party_id AND d.due + d.late_fee > d.paid))
    UNION ALL
    SELECT 'policy', p.id::text FROM savings.policy AS p
    WHERE p.holder_party = $1 AND p.state IN ('buying', 'active')
    UNION ALL
    SELECT 'claim', c.id::text FROM savings.claim AS c
    JOIN savings.policy AS p ON p.id = c.policy_id
    WHERE p.holder_party = $1
        AND c.state IN ('sending', 'received', 'information_needed', 'accepted')
) AS x
ORDER BY x.kind, x.id
LIMIT 500
