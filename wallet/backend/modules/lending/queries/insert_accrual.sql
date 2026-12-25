-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.accrual (loan_id, number, business_date, correction, base, fraction, posted,
    costs, closes)
SELECT l.id, 1 + (SELECT count(*)::integer FROM lending.accrual AS a WHERE a.loan_id = l.id),
    $2::text::date, $3, l.outstanding, $4::text::numeric, $5, $6, $7
FROM lending.loan AS l WHERE l.id = $1
