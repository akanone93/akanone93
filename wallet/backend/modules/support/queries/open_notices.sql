-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.id, n.services, n.channels, t.body, n.from_at, n.expected_until
FROM support.service_notice AS n
CROSS JOIN LATERAL (SELECT x.body FROM support.notice_text AS x WHERE x.notice_id = n.id
    ORDER BY x.language = $1 DESC, x.language LIMIT 1) AS t
WHERE n.state = 'published'
ORDER BY n.from_at DESC, n.id LIMIT 50
