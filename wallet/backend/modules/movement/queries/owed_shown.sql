-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, o.from_account, o.to_account, o.merchant_id, o.original_id, b.class, b.hash, b.shortfall
FROM movement.movement AS m
    JOIN movement.owed AS o ON o.quote_id = m.quote_id
    JOIN movement.owed_basis AS b ON b.quote_id = m.quote_id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
