-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.state, s.going_back, s.told, coalesce(s.switched_ms, 0), coalesce(s.back_until_ms, 0),
    coalesce(s.attempt, '00000000-0000-0000-0000-000000000000')
FROM migration.switch AS s WHERE s.row_id = ANY ($1) ORDER BY s.row_id FOR UPDATE
