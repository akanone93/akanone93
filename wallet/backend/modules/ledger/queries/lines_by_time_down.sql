-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Goes through the journals in the order of time. The times of a day bound what has to be read.
SELECT l.journal_id, l.line_no, l.account_id, l.side, l.amount, l.currency,
    coalesce(l.account_seq, r.account_seq), coalesce(l.balance_after, r.balance_after),
    (extract(epoch FROM l.posted_at) * 1000)::bigint
FROM ledger.journal AS j
JOIN ledger.line AS l ON l.journal_id = j.id AND l.business_date = j.business_date
JOIN ledger.account AS a ON a.id = l.account_id
LEFT JOIN ledger.rolled_line AS r ON r.journal_id = l.journal_id AND r.line_no = l.line_no
    AND r.business_date = l.business_date
WHERE ($1::uuid IS NULL OR l.account_id = $1) AND ($2::uuid IS NULL OR j.movement_id = $2)
    AND ($3::text IS NULL OR a.code = $3)
    AND ($4::text IS NULL OR (j.business_date = $4::text::date
        AND j.posted_at >= (SELECT d.opened_at FROM ledger.day AS d
            WHERE d.business_date = $4::text::date)
        AND j.posted_at <= (SELECT coalesce(d.settled_at, 'infinity') FROM ledger.day AS d
            WHERE d.business_date = $4::text::date)))
    AND (j.posted_at, j.id)
        <= (timestamptz 'epoch' + $5::bigint * interval '1 millisecond', $6)
    AND (j.posted_at, j.id, l.line_no)
        < (timestamptz 'epoch' + $5::bigint * interval '1 millisecond', $6, $7)
ORDER BY j.posted_at DESC, j.id DESC, l.line_no DESC LIMIT $8
