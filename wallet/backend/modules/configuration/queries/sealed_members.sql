-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.release_id, m.kind, m.name, m.number, m.content, m.created_by, m.id, m.schema_version
FROM config.member m WHERE m.release_id = ANY ($1)
ORDER BY m.release_id, m.kind, m.name
LIMIT 10000
