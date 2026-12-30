-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The update changes nothing and locks the row until the transaction ends.
INSERT INTO pricing.pair_sums (pair, movement_type, currency, period_end)
VALUES ($1, $2, $3, pricing.at($4))
ON CONFLICT (pair, movement_type, currency, period_end) DO UPDATE SET pair = excluded.pair
