-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.outcome, c.answer FROM agents.check_outlet($1, $2, $3, $4) AS c
LIMIT 1
