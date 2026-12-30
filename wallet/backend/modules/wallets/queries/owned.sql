-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id FROM wallet.wallet AS w
WHERE w.owner_ref = $1 AND w.state <> 'closed'
ORDER BY w.id
LIMIT 200
