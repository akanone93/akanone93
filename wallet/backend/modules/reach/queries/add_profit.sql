-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO reach.profit
    (window_code, product_code, period_from, period_to, currency, expected_minor)
VALUES ($1, $2, $3::text::date, $4::text::date, $5, $6)
ON CONFLICT (product_code, period_from, period_to, currency) DO NOTHING
