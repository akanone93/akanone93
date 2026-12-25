-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (to_jsonb(d) || jsonb_build_object('accrued', d.accrued::text))::text
FROM (
    SELECT DISTINCT ON (x.business_date) x.business_date, x.balance, x.rate_ppm, x.tier_code,
        x.terms_version, x.accrued
    FROM savings.interest_day AS x
    WHERE x.subject_id = $1 AND x.business_date BETWEEN $2::text::date AND $3::text::date
    ORDER BY x.business_date, x.revision DESC
) AS d
ORDER BY d.business_date
LIMIT 1100
