-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.notice_id FROM support.notice_watch AS w
JOIN support.service_notice AS n ON n.id = w.notice_id AND n.state = 'published'
WHERE w.notice_id = $1 AND w.party_id = $2 LIMIT 1
