-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT original_id, 'reverses' FROM movement.reversal WHERE movement_id = $1
UNION ALL
SELECT original_id, 'returns' FROM movement.return_of WHERE movement_id = $1
UNION ALL
SELECT s.original_id, 'refunds' FROM movement.movement AS m
    JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
    WHERE m.id = $1 AND s.original_id IS NOT NULL
LIMIT 10
