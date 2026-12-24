-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id FROM staff.session AS s
WHERE s.credential_id = $1 AND s.ended_at IS NULL ORDER BY s.id
LIMIT 1000
