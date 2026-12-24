-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO pricing.commissions (movement_id, movement_type, plan_code, plan_version,
    rule, currency, amount, charges, total, clawback, pair, pair_end)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, pricing.at($12))
