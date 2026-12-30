-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.rates
    (base, quote, mid, source, read_at, ends_at, state, max_jump, requested_by, confirmed_by)
VALUES ($1, $2, $3, $4, pricing.at($5), pricing.at($6), $7, $8, $9, $10)
