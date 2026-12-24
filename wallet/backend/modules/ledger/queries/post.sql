-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT p.r_outcome, p.r_account, p.r_available, p.r_journal, p.r_business_date, p.r_value_date,
        p.r_posted_at, p.r_seqs, p.r_balances
    FROM ledger.post($1, $2, $3, $4, $5::text::date, $6::text::date, $7, $8, $9, $10, $11, $12,
        $13, $14, $15, $16) AS p
)
SELECT d.r_outcome, d.r_account, d.r_available, d.r_journal,
    to_char(d.r_business_date, 'YYYY-MM-DD'), to_char(d.r_value_date, 'YYYY-MM-DD'),
    (extract(epoch FROM d.r_posted_at) * 1000)::bigint, d.r_seqs, d.r_balances
FROM done AS d
