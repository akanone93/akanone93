-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id FROM wallet.wallet AS w
WHERE w.currency = $1 AND w.state <> 'closed' AND w.id > $2
ORDER BY w.id
LIMIT $3
