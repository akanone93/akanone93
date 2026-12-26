-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.day_of_customer($1, $2, agents.local_date($3, $4))
LIMIT 1
