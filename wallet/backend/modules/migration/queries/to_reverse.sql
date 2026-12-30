-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.wallet_id, o.currency, o.amount, o.held FROM migration.opening AS o
WHERE o.run_id = $1 AND o.posted AND NOT o.reversed ORDER BY o.wallet_id LIMIT $2
