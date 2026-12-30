-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, s.merchant_id, s.account
FROM movement.movement AS m JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
