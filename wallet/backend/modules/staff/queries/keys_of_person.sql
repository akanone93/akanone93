-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.credential_id, c.public_key, c.model, c.kind, c.state, c.last_used_at, c.thumbprint
FROM staff.credential AS c WHERE c.person_id = $1 ORDER BY c.id
LIMIT 1000
