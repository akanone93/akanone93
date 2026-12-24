-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.position_entries (movement_id, currency, units)
SELECT $1, k.currency, k.units FROM unnest($2::text[], $3::bigint[]) AS k (currency, units)
ORDER BY k.currency
ON CONFLICT (movement_id, currency) DO NOTHING
