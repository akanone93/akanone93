-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.journal_id, l.line_no, l.account_id, l.side, l.amount, l.currency,
    coalesce(l.account_seq, r.account_seq), coalesce(l.balance_after, r.balance_after),
    (extract(epoch FROM l.posted_at) * 1000)::bigint
FROM ledger.line AS l
JOIN ledger.journal AS j ON j.id = l.journal_id AND j.business_date = l.business_date
JOIN ledger.account AS a ON a.id = l.account_id
LEFT JOIN ledger.rolled_line AS r ON r.journal_id = l.journal_id AND r.line_no = l.line_no
    AND r.business_date = l.business_date
WHERE l.account_id = $1::uuid AND ($2::uuid IS NULL OR j.movement_id = $2)
    AND ($3::text IS NULL OR a.code = $3)
    AND ($4::text IS NULL OR l.business_date = $4::text::date)
    AND (l.posted_at, l.journal_id, l.line_no)
        < (timestamptz 'epoch' + $5::bigint * interval '1 millisecond', $6, $7)
ORDER BY l.posted_at DESC, l.journal_id DESC, l.line_no DESC LIMIT $8
