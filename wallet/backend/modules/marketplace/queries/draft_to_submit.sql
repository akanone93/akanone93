-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.revision, v.state, v.artifact, v.scopes, v.capabilities, v.addresses, a.kind
FROM market.version AS v JOIN market.mini_app AS a ON a.id = v.mini_app_id
WHERE v.mini_app_id = $1 AND v.number = $2
LIMIT 1
