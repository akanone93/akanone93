-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.kind, m.name FROM config.member m
WHERE m.release_id = $1 AND NOT EXISTS (SELECT FROM config.trial t
    WHERE t.kind = m.kind AND t.content_hash = m.content_hash AND t.run = 'trial')
ORDER BY m.kind, m.name
LIMIT 500
