-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.auto_run (id, auto_id, number, bill_key, amount, currency, noticed_on, pay_date)
SELECT $1, a.id, (SELECT coalesce(max(r.number), 0) + 1 FROM payment.auto_run r WHERE r.auto_id = a.id),
    $3, $4, a.currency, $5::text::date,
    greatest(coalesce($6::text::date, $5::text::date), $5::text::date + $7::int)
FROM payment.auto_pay a
WHERE a.id = $2 AND a.state = 'active'
    AND ($6::text IS NULL OR $5::text::date >= $6::text::date - $7::int)
    AND NOT EXISTS (SELECT 1 FROM payment.purchase p WHERE p.bill_key = $3
        AND p.party_id = a.party_id AND p.state IN ('submitted', 'succeeded'))
ON CONFLICT (auto_id, bill_key) DO NOTHING
RETURNING to_char(pay_date, 'YYYY-MM-DD')
