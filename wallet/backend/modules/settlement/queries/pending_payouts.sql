-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM settlement.batch b
WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'paying'
LIMIT 1
