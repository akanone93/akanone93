-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT agents.statement_lines($1, $2, agents.local_date($3, $4))
LIMIT 1
