-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT savings.group_view(m.group_id) FROM savings.member AS m
WHERE m.party_id = $1 AND ($2::uuid IS NULL OR m.group_id > $2)
    AND m.state IN ('invited', 'accepted', 'active', 'leaving')
ORDER BY m.group_id
LIMIT $3
