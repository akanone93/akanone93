-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH m AS (SELECT p.biller_id, count(*) AS total,
        count(*) FILTER (WHERE p.state = 'failed') AS failed
    FROM payment.purchase p
    WHERE p.ended_at > transaction_timestamp() - make_interval(secs => $1::bigint)
        AND (p.state = 'succeeded' OR p.end_cause = 'failed')
    GROUP BY p.biller_id)
UPDATE payment.biller b SET state = 'disturbed', state_set_by = 'measurement',
    state_reason = 'failure_share'
FROM m WHERE b.id = m.biller_id AND b.state = 'active' AND m.total >= $2
    AND m.failed * 100 > m.total * $3
RETURNING b.id, (m.failed * 1000000 / m.total)::bigint
