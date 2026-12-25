-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH measured AS (
    SELECT f.currency, f.actual_7 AS actual, abs(f.actual_7::numeric - f.expected[7]) AS error
    FROM insight.forecast AS f
    JOIN insight.status AS s ON s.party_id = f.party_id AND s.consent_no = f.consent_no
        AND s.state IN ('building', 'ready')
    WHERE f.made_on BETWEEN $1::text::date - 13 AND $1::text::date - 7 AND f.actual_7 IS NOT NULL
    UNION ALL
    SELECT f.currency, f.actual_30, abs(f.actual_30::numeric - f.expected[30])
    FROM insight.forecast AS f
    JOIN insight.status AS s ON s.party_id = f.party_id AND s.consent_no = f.consent_no
        AND s.state IN ('building', 'ready')
    WHERE f.made_on BETWEEN $1::text::date - 36 AND $1::text::date - 30
        AND f.actual_30 IS NOT NULL
)
SELECT m.currency,
    percentile_disc(0.5) WITHIN GROUP (ORDER BY least(m.error, 9000000000000000000))::bigint,
    percentile_disc(0.5) WITHIN GROUP (ORDER BY
        least(trunc(m.error * 1000000 / greatest(abs(m.actual::numeric), 1)), 1000000000))::bigint
FROM measured AS m GROUP BY m.currency ORDER BY m.currency LIMIT 50
