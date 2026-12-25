-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT g.id, g.kind, g.at, g.device_id, g.session_id, s.place, g.code, g.approval_id
FROM identity.signal AS g
LEFT JOIN identity.session AS s ON s.id = g.session_id
WHERE g.party_id = $1 AND ($2::uuid IS NULL OR g.id < $2)
    AND ($3::timestamptz IS NULL OR g.at >= $3)
ORDER BY g.id DESC LIMIT $4
