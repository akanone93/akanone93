-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT amount, charges, commission FROM pricing.pair_sums
WHERE pair = $1 AND movement_type = $2 AND currency = $3 AND period_end = pricing.at($4)
LIMIT 1
