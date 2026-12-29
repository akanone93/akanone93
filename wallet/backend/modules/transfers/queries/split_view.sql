-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT jsonb_build_object('total', s.total, 'currency', s.currency,
    'closed', s.state = 'closed' OR NOT EXISTS (SELECT 1 FROM transfer.money_request m
        WHERE m.split_id = s.id AND m.state = 'open'),
    'shares', (SELECT jsonb_agg(jsonb_build_object('party', h.party_id, 'amount', h.amount,
            'request', h.request_id,
            'state', CASE WHEN h.request_id IS NULL THEN 'own' ELSE r.state END)
            ORDER BY h.position)
        FROM transfer.split_share h
        LEFT JOIN transfer.money_request r ON r.id = h.request_id
        WHERE h.split_id = s.id))::text
FROM transfer.split s WHERE s.id = $1::text::uuid AND s.owner_party_id = $2
LIMIT 1
