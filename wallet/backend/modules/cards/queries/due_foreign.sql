-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT connector, clearing_ref, amount_currency, amount_minor, currency, cleared_ms
FROM cards.foreign_payment WHERE reference = 'due'
ORDER BY cleared_ms, connector, clearing_ref LIMIT 200
