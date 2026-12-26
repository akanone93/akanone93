-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.from_currency, r.to_currency, $3::text::date >= r.in_force_on,
    wallet.converted($2::bigint,
        CASE WHEN r.from_currency = $1 THEN r.numerator ELSE r.denominator END,
        CASE WHEN r.from_currency = $1 THEN r.denominator ELSE r.numerator END,
        r.rounding)
FROM wallet.dual_period AS p
JOIN wallet.replacement AS r ON r.from_currency = p.from_currency
WHERE (r.from_currency = $1 OR r.to_currency = $1)
    AND $3::text::date BETWEEN p.starts_on AND p.ends_on
ORDER BY r.in_force_on DESC
LIMIT 1
