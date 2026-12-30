-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT owner_ref, amount, holders FROM wallet.pack_claims($1, $2::text::date, $3, 1000)
WHERE NOT $4
UNION ALL
SELECT owner_ref, amount, holders FROM wallet.pack_others($1, $2::text::date, $3, 1000)
WHERE $4
ORDER BY owner_ref LIMIT 1000
