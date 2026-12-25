-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.product_code, p.period_from::text, p.period_to::text, p.currency, p.expected_minor,
    p.actual_minor
FROM reach.profit AS p
WHERE p.window_code = $1 AND p.period_from <= $3::text::date AND p.period_to >= $2::text::date
ORDER BY p.period_from, p.product_code, p.currency LIMIT 500
