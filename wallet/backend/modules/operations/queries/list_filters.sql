-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, name, page, codes FROM operations.filter
WHERE owner = $1 AND NOT ended
ORDER BY name
LIMIT 100
