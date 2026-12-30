-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.own_hours (party, limit_code, from_minute, to_minute, changed_at)
VALUES ($1, $2, $3::bigint, $4::bigint, pricing.at($5))
-- The update changes nothing and locks the row until the transaction ends.
ON CONFLICT (party, limit_code) DO UPDATE SET party = excluded.party
