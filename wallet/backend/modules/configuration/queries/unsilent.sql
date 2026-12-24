-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.name FROM config.member m
WHERE m.release_id = $1 AND m.kind = 'risk_rules' AND NOT EXISTS (SELECT FROM config.trial t
    WHERE t.kind = m.kind AND t.content_hash = m.content_hash AND t.run = 'silent')
ORDER BY m.name
LIMIT 500
