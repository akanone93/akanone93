-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT original_id, 'reverses' FROM movement.reversal WHERE movement_id = $1
UNION ALL
SELECT original_id, 'returns' FROM movement.return_of WHERE movement_id = $1
UNION ALL
SELECT s.original_id, 'refunds' FROM movement.movement AS m
    JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
    WHERE m.id = $1 AND s.original_id IS NOT NULL
UNION ALL
SELECT o.original_id, CASE m.movement_type WHEN 'chargeback' THEN 'charges_back' ELSE 'corrects' END
    FROM movement.movement AS m JOIN movement.owed AS o ON o.quote_id = m.quote_id
    WHERE m.id = $1 AND o.original_id IS NOT NULL
LIMIT 10
