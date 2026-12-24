-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT u.hit, count(*) FROM risk.silent_run AS s
JOIN risk.decision AS d ON d.at >= s.started_at
CROSS JOIN unnest(d.silent) AS u (hit)
WHERE s.version_id = $1 AND starts_with(u.hit, s.content_hash || ':')
GROUP BY u.hit ORDER BY u.hit LIMIT $2
