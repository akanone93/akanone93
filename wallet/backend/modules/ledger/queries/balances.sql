-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- One statement, so one state. Waiting lines that raise the balance are booked, not available.
SELECT b.account_id, a.currency, s.booked + p.raised - p.lowered, b.held,
    s.booked - p.lowered - b.held - coalesce(b.lowest, 0), b.last_seq,
    (extract(epoch FROM statement_timestamp()) * 1000)::bigint
FROM unnest($1::uuid[]) WITH ORDINALITY AS w (id, place)
JOIN ledger.balance AS b ON b.account_id = w.id
JOIN ledger.account AS a ON a.id = w.id
CROSS JOIN LATERAL (SELECT CASE b.normal_side WHEN 'debit' THEN b.booked_debit - b.booked_credit
    ELSE b.booked_credit - b.booked_debit END AS booked) AS s
CROSS JOIN LATERAL (
    SELECT coalesce(sum(q.amount) FILTER (WHERE q.side = b.normal_side), 0)::bigint AS raised,
        coalesce(sum(q.amount) FILTER (WHERE q.side <> b.normal_side), 0)::bigint AS lowered
    FROM ledger.pending_line AS q WHERE q.account_id = b.account_id
) AS p
ORDER BY w.place LIMIT 100
