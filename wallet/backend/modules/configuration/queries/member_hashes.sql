-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.kind, m.name, encode(m.content_hash, 'hex') FROM config.member m
WHERE m.release_id = $1
ORDER BY m.kind, m.name
LIMIT 500
