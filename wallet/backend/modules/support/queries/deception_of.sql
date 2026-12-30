-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.refund, x.in_time, x.refund_max, x.excess_max, x.share, x.reasons, x.refund_hours,
    x.failing, b.returned, b.least_due, b.most_due,
    EXISTS (SELECT 1 FROM support.deception_due AS s
        WHERE s.dispute_id = x.dispute_id AND s.kind = 'set_against')
FROM support.deception AS x CROSS JOIN LATERAL support.deception_bounds(x.dispute_id) AS b
WHERE x.dispute_id = $1
LIMIT 1
