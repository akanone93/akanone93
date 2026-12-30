-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.person_id, c.credential_id, c.model, c.thumbprint, c.kind, c.state, c.last_used_at
FROM staff.credential AS c WHERE c.id = $1
LIMIT 1
