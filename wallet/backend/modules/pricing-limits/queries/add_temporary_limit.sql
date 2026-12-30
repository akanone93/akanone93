-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.temporary_limits (party, limit_code, maximum, currency, from_at, until_at,
    reason, requested_by, confirmed_by)
VALUES ($1, $2, $3, $4, pricing.at($5), pricing.at($6), $7, $8, $9)
