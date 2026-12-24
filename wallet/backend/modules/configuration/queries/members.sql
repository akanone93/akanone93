-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT kind, name, number, content, encode(content_hash, 'hex'), id
FROM config.member WHERE release_id = $1 ORDER BY kind, name
LIMIT 1000
