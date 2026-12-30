-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.container_id FROM movement.container_order AS x
WHERE x.closed_ms IS NULL AND x.container_id > $1
ORDER BY x.container_id LIMIT $2
