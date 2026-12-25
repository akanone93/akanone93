-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Every check of the books in one statement, so that all of it sees the same moment. $1 is the
-- first business day that is looked at; 0001-01-01 is everything.
WITH base AS MATERIALIZED (
    SELECT a.id, a.currency, a.normal_side, a.policy, a.overdraft_limit,
        coalesce(e.business_date, date '0001-01-01') AS upto,
        coalesce(e.booked_debit, 0) AS debit, coalesce(e.booked_credit, 0) AS credit
    FROM ledger.account AS a LEFT JOIN LATERAL (
        SELECT d.business_date, d.booked_debit, d.booked_credit FROM ledger.day_balance AS d
        WHERE d.account_id = a.id AND d.business_date < $1::text::date
        ORDER BY d.business_date DESC LIMIT 1
    ) AS e ON true
),
moved AS MATERIALIZED (
    SELECT l.account_id, l.side, l.amount, coalesce(l.account_seq, r.account_seq) AS seq,
        p.journal_id IS NOT NULL AS waits
    FROM base AS b
    JOIN ledger.line AS l ON l.account_id = b.id AND l.business_date > b.upto
    LEFT JOIN ledger.rolled_line AS r ON r.journal_id = l.journal_id AND r.line_no = l.line_no
        AND r.business_date = l.business_date
    LEFT JOIN ledger.pending_line AS p ON p.account_id = l.account_id
        AND p.journal_id = l.journal_id AND p.line_no = l.line_no
),
sums AS (
    SELECT m.account_id,
        coalesce(sum(m.amount) FILTER (WHERE m.side = 'debit'), 0) AS debit,
        coalesce(sum(m.amount) FILTER (WHERE m.side = 'credit'), 0) AS credit,
        count(m.seq) - count(DISTINCT m.seq)
            + count(*) FILTER (WHERE m.seq IS NULL AND NOT m.waits) AS misplaced
    FROM moved AS m GROUP BY m.account_id
),
waiting AS (
    SELECT p.account_id,
        coalesce(sum(p.amount) FILTER (WHERE p.side = 'debit'), 0) AS debit,
        coalesce(sum(p.amount) FILTER (WHERE p.side = 'credit'), 0) AS credit
    FROM ledger.pending_line AS p GROUP BY p.account_id
),
books AS MATERIALIZED (
    SELECT b.id, b.currency, b.normal_side, b.policy, b.overdraft_limit,
        c.booked_debit, c.booked_credit, c.held, c.last_seq,
        b.debit + coalesce(s.debit, 0) - coalesce(w.debit, 0) AS debit,
        b.credit + coalesce(s.credit, 0) - coalesce(w.credit, 0) AS credit,
        coalesce(w.debit, 0) AS waiting_debit, coalesce(w.credit, 0) AS waiting_credit,
        coalesce(s.misplaced, 0) AS misplaced
    FROM base AS b
    LEFT JOIN ledger.balance AS c ON c.account_id = b.id
    LEFT JOIN sums AS s ON s.account_id = b.id
    LEFT JOIN waiting AS w ON w.account_id = b.id
),
unbalanced AS (
    SELECT l.journal_id, l.currency,
        sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) AS off
    FROM ledger.line AS l WHERE l.business_date >= $1::text::date
    GROUP BY l.journal_id, l.currency
    HAVING sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) <> 0
),
-- What the settled days should have stored; only a proof of everything looks at it.
grown AS (
    SELECT l.account_id, l.business_date,
        sum(coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0)) OVER w AS debit,
        sum(coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0)) OVER w AS credit
    FROM ledger.line AS l WHERE $1::text::date = date '0001-01-01'
    GROUP BY l.account_id, l.business_date
    WINDOW w AS (PARTITION BY l.account_id ORDER BY l.business_date)
),
settled AS (
    SELECT d.business_date, d.journals FROM ledger.day AS d
    WHERE d.settled_at IS NOT NULL AND $1::text::date = date '0001-01-01'
),
totals AS (
    SELECT l.business_date, a.code, l.currency,
        coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0) AS debit,
        coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0) AS credit
    FROM settled AS s JOIN ledger.line AS l ON l.business_date = s.business_date
    JOIN ledger.account AS a ON a.id = l.account_id
    GROUP BY l.business_date, a.code, l.currency
),
findings (check_code, account_id, journal_id, currency, expected, found) AS (
    SELECT 'journal_balanced', l.account_id, u.journal_id, u.currency, 0::numeric, u.off
    FROM unbalanced AS u JOIN ledger.line AS l
        ON l.journal_id = u.journal_id AND l.currency = u.currency
    UNION ALL
    SELECT 'journal_lines', NULL::uuid, j.id, NULL, j.line_count, count(l.line_no)
    FROM ledger.journal AS j LEFT JOIN ledger.line AS l
        ON l.journal_id = j.id AND l.business_date = j.business_date
    WHERE j.business_date >= $1::text::date
    GROUP BY j.id, j.business_date, j.line_count HAVING count(l.line_no) <> j.line_count
    UNION ALL
    SELECT 'balance_debit', b.id, NULL, b.currency, b.debit, b.booked_debit
    FROM books AS b WHERE b.booked_debit IS DISTINCT FROM b.debit
    UNION ALL
    SELECT 'balance_credit', b.id, NULL, b.currency, b.credit, b.booked_credit
    FROM books AS b WHERE b.booked_credit IS DISTINCT FROM b.credit
    UNION ALL
    SELECT 'zero_sum', NULL, NULL, b.currency, 0, sum(b.booked_debit + b.waiting_debit
        - b.booked_credit - b.waiting_credit)
    FROM books AS b GROUP BY b.currency
    HAVING sum(b.booked_debit + b.waiting_debit - b.booked_credit - b.waiting_credit) <> 0
    UNION ALL
    SELECT 'held_total', b.id, NULL, b.currency, coalesce(h.total, 0), b.held
    FROM books AS b LEFT JOIN (
        SELECT x.account_id, sum(x.amount - x.captured - x.released) AS total
        FROM ledger.hold AS x WHERE x.state = 'active' GROUP BY x.account_id
    ) AS h ON h.account_id = b.id
    WHERE b.held IS DISTINCT FROM coalesce(h.total, 0)
    UNION ALL
    SELECT 'sequence', b.id, NULL, NULL, g.last, b.last_seq
    FROM books AS b CROSS JOIN LATERAL (SELECT greatest(
        coalesce((SELECT max(l.account_seq) FROM ledger.line AS l WHERE l.account_id = b.id), 0),
        coalesce((SELECT max(r.account_seq) FROM ledger.rolled_line AS r
            WHERE r.account_id = b.id), 0)) AS last) AS g
    WHERE b.last_seq IS DISTINCT FROM g.last OR b.misplaced <> 0
    UNION ALL
    SELECT 'sequence', m.account_id, NULL, NULL, m.seq - 1, m.seq
    FROM moved AS m WHERE m.seq > 1
        AND NOT EXISTS (SELECT FROM ledger.line AS l
            WHERE l.account_id = m.account_id AND l.account_seq = m.seq - 1)
        AND NOT EXISTS (SELECT FROM ledger.rolled_line AS r
            WHERE r.account_id = m.account_id AND r.account_seq = m.seq - 1)
    UNION ALL
    SELECT 'policy', p.id, NULL, p.currency, p.lowest, p.available
    FROM (SELECT b.id, b.currency,
            CASE b.policy WHEN 'no_overdraft' THEN 0
                WHEN 'overdraft' THEN -b.overdraft_limit END AS lowest,
            CASE b.normal_side WHEN 'debit' THEN b.booked_debit - b.booked_credit
                ELSE b.booked_credit - b.booked_debit END - b.held AS available
        FROM books AS b) AS p
    WHERE p.available < p.lowest
    UNION ALL
    SELECT 'pending', p.account_id, p.journal_id, NULL, l.amount, p.amount
    FROM ledger.pending_line AS p LEFT JOIN ledger.line AS l ON l.journal_id = p.journal_id
        AND l.line_no = p.line_no AND l.account_id = p.account_id
    WHERE (l.side, l.amount) IS DISTINCT FROM (p.side, p.amount)
    UNION ALL
    SELECT 'day_balance', coalesce(g.account_id, d.account_id), NULL, NULL,
        g.debit + g.credit, d.booked_debit::numeric + d.booked_credit
    FROM (SELECT g.account_id, g.business_date, g.debit, g.credit FROM grown AS g JOIN settled AS s USING (business_date)) AS g
    FULL JOIN (SELECT x.account_id, x.business_date, x.booked_debit, x.booked_credit FROM ledger.day_balance AS x
        WHERE $1::text::date = date '0001-01-01') AS d
        ON d.account_id = g.account_id AND d.business_date = g.business_date
    WHERE (g.debit, g.credit) IS DISTINCT FROM (d.booked_debit, d.booked_credit)
    UNION ALL
    SELECT 'day_total', NULL, NULL, coalesce(t.currency, d.currency),
        t.debit + t.credit, d.debit::numeric + d.credit
    FROM totals AS t FULL JOIN (SELECT x.business_date, x.code, x.currency, x.debit, x.credit FROM ledger.day_total AS x
        WHERE $1::text::date = date '0001-01-01') AS d
        ON d.business_date = t.business_date AND d.code = t.code AND d.currency = t.currency
    WHERE (t.debit, t.credit) IS DISTINCT FROM (d.debit, d.credit)
    UNION ALL
    SELECT 'day_journals', NULL, NULL, NULL, count(j.id), s.journals
    FROM settled AS s LEFT JOIN ledger.journal AS j ON j.business_date = s.business_date
    GROUP BY s.business_date, s.journals HAVING count(j.id) <> s.journals
)
SELECT f.check_code, f.account_id, f.journal_id, f.currency,
    least(greatest(f.expected, -9223372036854775808), 9223372036854775807)::bigint, least(greatest(f.found, -9223372036854775808), 9223372036854775807)::bigint
FROM findings AS f ORDER BY f.check_code, f.account_id, f.journal_id LIMIT 10000
