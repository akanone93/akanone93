-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.journal_id, l.line_no, l.account_id, l.side, l.amount, l.currency,
    coalesce(l.account_seq, r.account_seq), coalesce(l.balance_after, r.balance_after),
    (extract(epoch FROM l.posted_at) * 1000)::bigint
FROM ledger.journal_key AS k
JOIN ledger.line AS l ON l.journal_id = k.journal_id AND l.business_date = k.business_date
LEFT JOIN ledger.rolled_line AS r ON r.journal_id = l.journal_id AND r.line_no = l.line_no
    AND r.business_date = l.business_date
WHERE k.journal_id = $1 ORDER BY l.line_no LIMIT 1000
