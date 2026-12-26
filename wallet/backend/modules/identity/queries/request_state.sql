-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state FROM identity.request WHERE caller = $1 AND operation = $2 AND key = $3
LIMIT 1
