-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.notice_id, w.party_id, n.services FROM support.service_notice AS n
JOIN support.notice_watch AS w ON w.notice_id = n.id AND w.told_at IS NULL
WHERE n.state = 'over'
ORDER BY w.notice_id, w.party_id LIMIT 200
