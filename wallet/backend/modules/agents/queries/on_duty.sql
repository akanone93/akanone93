-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.on_duty($1, $2, $3, $4)
LIMIT 1
