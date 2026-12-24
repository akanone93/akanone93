-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_char(d.business_date, 'YYYY-MM-DD'), d.state,
    coalesce(d.journals, (SELECT count(*) FROM ledger.journal AS j
        WHERE j.business_date = d.business_date)), p.result
FROM ledger.day AS d LEFT JOIN ledger.proof AS p ON p.number = d.proof_number
WHERE ($1::text IS NULL OR d.business_date >= $1::text::date)
    AND ($2::text IS NULL OR d.business_date <= $2::text::date)
    AND ($3::text IS NULL OR d.business_date < $3::text::date)
ORDER BY d.business_date DESC LIMIT $4
