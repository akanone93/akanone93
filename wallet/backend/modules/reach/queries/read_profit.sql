-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.expected_minor, p.actual_minor FROM reach.profit AS p
WHERE p.product_code = $1 AND p.period_from = $2::text::date AND p.period_to = $3::text::date
    AND p.currency = $4 LIMIT 1
