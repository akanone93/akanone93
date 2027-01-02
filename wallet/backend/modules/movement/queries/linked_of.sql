-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.original_id, 'reverses', c.amount FROM movement.reversal AS v
    LEFT JOIN movement.reversal_claim AS c ON c.movement_id = v.movement_id
    WHERE v.movement_id = $1
UNION ALL
SELECT original_id, 'returns', NULL::bigint FROM movement.return_of WHERE movement_id = $1
UNION ALL
SELECT s.original_id, 'refunds', NULL::bigint FROM movement.movement AS m
    JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
    WHERE m.id = $1 AND s.original_id IS NOT NULL
UNION ALL
SELECT o.original_id, CASE m.movement_type WHEN 'chargeback' THEN 'charges_back' ELSE 'corrects' END,
        NULL::bigint
    FROM movement.movement AS m JOIN movement.owed AS o ON o.quote_id = m.quote_id
    WHERE m.id = $1 AND o.original_id IS NOT NULL
LIMIT 10
