-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE reach.profit AS p SET actual_minor = $5
WHERE p.product_code = $1 AND p.period_from = $2::text::date AND p.period_to = $3::text::date
    AND p.currency = $4 AND p.actual_minor IS NULL
