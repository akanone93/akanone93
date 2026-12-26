-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.batch_debit (loan_id, batch_id, amount)
SELECT v.id, $2, v.amount FROM (SELECT l.id, least($3::bigint, l.outstanding + l.interest_due
        + l.penalty_due + l.costs_due - (SELECT coalesce(sum(d.amount), 0)
            FROM lending.batch_debit AS d WHERE d.loan_id = l.id AND d.state = 'sent'))::bigint
        AS amount
    FROM lending.loan AS l WHERE l.id = $1) AS v
WHERE v.amount > 0
RETURNING amount
