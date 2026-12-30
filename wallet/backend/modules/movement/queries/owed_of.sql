-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT q.movement_type, o.from_account, o.to_account, o.owner_ref, o.merchant_id, q.source,
    q.destination, q.currency, q.amount, q.content_hash
FROM movement.owed AS o JOIN movement.quote AS q ON q.id = o.quote_id
WHERE o.quote_id = $1 AND o.module = $2
LIMIT 1
