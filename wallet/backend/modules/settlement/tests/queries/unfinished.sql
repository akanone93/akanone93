-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.state, b.id FROM settlement.batch b
WHERE b.counterparty = $1 AND b.state NOT IN ('open', 'paid', 'carried')
ORDER BY b.number LIMIT 100
