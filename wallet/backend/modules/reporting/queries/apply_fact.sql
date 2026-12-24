-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A newer version replaces; an older one is left out; the same version with other content is
-- answered as a conflict, because then one of the two is wrong.
WITH written AS (
    INSERT INTO reporting.fact AS f
        (data_set, record_key, version, business_date, category, currency, amount)
    VALUES ($1, $2, $3, $4::text::date, $5, $6, $7)
    ON CONFLICT (data_set, record_key) DO UPDATE SET
        version = excluded.version, business_date = excluded.business_date,
        category = excluded.category, currency = excluded.currency, amount = excluded.amount
    WHERE excluded.version > f.version
    RETURNING 1
)
SELECT CASE
    WHEN EXISTS (SELECT 1 FROM written) THEN 'applied'
    WHEN EXISTS (
        SELECT 1 FROM reporting.fact f WHERE f.data_set = $1 AND f.record_key = $2
            AND f.version = $3 AND (f.business_date, f.category, f.currency, f.amount)
                IS DISTINCT FROM ($4::text::date, $5, $6, $7)
    ) THEN 'conflict'
    ELSE 'old'
END
