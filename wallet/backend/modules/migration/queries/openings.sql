-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.wallet_id, o.run_id, o.currency, o.amount, o.held, o.posted, o.reversed FROM migration.opening AS o
WHERE o.environment = $1 AND o.wallet_id = ANY (string_to_array($2, ','))
LIMIT 100000
