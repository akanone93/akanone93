-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.accrual (loan_id, number, business_date, correction, base, fraction, posted,
    costs, closes)
SELECT l.id, 1 + (SELECT count(*)::integer FROM lending.accrual AS a WHERE a.loan_id = l.id),
    $2::text::date, false, l.outstanding, r.fraction::numeric, 0, 0, false
FROM jsonb_to_recordset($1::text::jsonb) AS r (id text, fraction text)
    JOIN lending.loan AS l ON l.id = r.id
WHERE r.fraction IS NOT NULL
