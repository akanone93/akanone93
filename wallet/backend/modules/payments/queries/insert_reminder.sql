-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.reminder (saved_id, bill_key, moment)
SELECT $1, $2, x.moment FROM (SELECT CASE
    WHEN $3::text::date = $4::text::date THEN 'due'
    WHEN $3::text::date >= $4::text::date - $5::int AND $3::text::date < $4::text::date
        THEN 'before' END AS moment) x
WHERE x.moment IS NOT NULL AND NOT EXISTS (SELECT 1 FROM payment.saved_biller b
    JOIN payment.stopped_party s ON s.party_id = b.party_id AND s.stopped WHERE b.id = $1)
    AND NOT EXISTS (SELECT 1 FROM payment.purchase p
    WHERE p.bill_key = $2 AND p.state IN ('submitted', 'succeeded'))
ON CONFLICT (saved_id, bill_key, moment) DO NOTHING
