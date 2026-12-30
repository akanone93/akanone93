-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT m.id, x.currency, x.received, x.margin, x.rate
FROM movement.movement AS m JOIN movement.exchange_quote AS x ON x.quote_id = m.quote_id
WHERE m.id = ANY ($1)
LIMIT cardinality($1)
