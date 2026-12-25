-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*), count(*) FILTER (WHERE p.state = 'succeeded'),
    count(*) FILTER (WHERE p.state = 'failed'),
    count(*) FILTER (WHERE t.state = 'missing'),
    coalesce((percentile_disc(0.5) WITHIN GROUP (ORDER BY
        extract(epoch FROM p.ended_at - p.submitted_at))
        FILTER (WHERE p.state = 'succeeded'))::bigint, 0)
FROM payment.purchase p LEFT JOIN payment.token t ON t.purchase_id = p.id
WHERE p.biller_id = $1
    AND p.ended_at > transaction_timestamp() - make_interval(secs => $2::bigint)
    AND (p.state = 'succeeded' OR p.end_cause = 'failed')
LIMIT 1
