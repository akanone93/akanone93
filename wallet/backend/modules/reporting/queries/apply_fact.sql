-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A newer version replaces; an older one is left out; the same version with other content is
-- answered as a conflict, because then one of the two is wrong.
WITH written AS (
    INSERT INTO report.fact AS f (data_set, record_key, version, business_date, category,
        currency, amount, party_id, detail)
    VALUES ($1, $2, $3, $4::text::date, $5, $6, $7, $8, $9)
    ON CONFLICT (data_set, record_key) DO UPDATE SET
        version = excluded.version, business_date = excluded.business_date,
        category = excluded.category, currency = excluded.currency, amount = excluded.amount,
        party_id = excluded.party_id, detail = excluded.detail, live = true
    WHERE excluded.version > f.version
    RETURNING 1
)
SELECT CASE
    WHEN EXISTS (SELECT 1 FROM written) THEN 'applied'
    WHEN EXISTS (
        SELECT 1 FROM report.fact f WHERE f.data_set = $1 AND f.record_key = $2
            AND f.version = $3
            AND (f.business_date, f.category, f.currency, f.amount, f.party_id, f.detail)
                IS DISTINCT FROM ($4::text::date, $5, $6, $7, CASE WHEN EXISTS (SELECT 1
                FROM report.erased e WHERE e.party_digest = sha256(convert_to($8, 'UTF8')))
                THEN NULL ELSE $8 END, $9)
    ) THEN 'conflict'
    ELSE 'old'
END
