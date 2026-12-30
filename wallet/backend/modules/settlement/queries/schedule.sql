-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.schedule FROM settlement.agreement a
WHERE a.agreement_id = $1 AND (a.version = $2 OR $2 = 0)
ORDER BY a.version DESC
LIMIT 1
