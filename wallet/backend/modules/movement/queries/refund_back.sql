-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT s.fee_back, s.tax_back, s.tax_from, m.charge_codes, m.charge_amounts
FROM movement.shop_quote AS s JOIN movement.movement AS m ON m.id = s.original_id
WHERE s.quote_id = $1
LIMIT 1
