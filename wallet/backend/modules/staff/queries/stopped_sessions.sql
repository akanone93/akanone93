-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.person_id FROM staff.session AS s
JOIN staff.credential AS c ON c.id = s.credential_id
WHERE s.ended_at IS NULL AND (s.browser_key = ANY($1) OR c.thumbprint = ANY($1)
    OR c.credential_id = ANY($1)) ORDER BY s.id
LIMIT 1000
