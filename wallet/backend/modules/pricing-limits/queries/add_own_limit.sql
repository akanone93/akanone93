-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- A new row holds no own limit; the change itself is made under the lock.
INSERT INTO pricing.own_limits (party, group_code, period, currency, changed_at)
VALUES ($1, $2, $3, $4, pricing.at($5))
-- The update changes nothing and locks the row until the transaction ends.
ON CONFLICT (party, group_code, period) DO UPDATE SET party = excluded.party
