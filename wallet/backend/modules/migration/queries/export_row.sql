-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.state, coalesce((extract(epoch FROM e.delivered_at) * 1000)::bigint, 0),
    coalesce(e.manifest_hash, ''), coalesce(e.certificate, '')
FROM migration.export AS e WHERE e.id = $1 LIMIT 1
