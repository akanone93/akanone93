-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.owner_ref, d.currency, d.owed
FROM movement.debts_of($2) AS d
WHERE (d.owner_ref, d.currency) > ($3, $4)
ORDER BY d.owner_ref, d.currency LIMIT $1
