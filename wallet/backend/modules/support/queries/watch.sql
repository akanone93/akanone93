-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.notice_watch (notice_id, party_id)
SELECT n.id, $2 FROM support.service_notice AS n WHERE n.id = $1 AND n.state = 'published'
ON CONFLICT (notice_id, party_id) DO NOTHING
