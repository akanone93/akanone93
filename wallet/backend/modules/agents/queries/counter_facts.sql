-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (s.amount_minor + s.fee_minor + s.tax_minor)::bigint, s.currency, o.number, o.public_name,
    s.movement_id
FROM agents.cash_service AS s JOIN agents.outlet AS o ON o.outlet_id = s.outlet_id
WHERE s.quote_id = $1 AND s.movement_id IS NOT NULL
LIMIT 1
