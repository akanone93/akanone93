-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.person, c.rule, c.approvers, c.until_ms, c.agreed_ms, d.executions, d.last_day::text
FROM movement.mandate_company AS c JOIN movement.mandate AS d ON d.id = c.mandate_id
WHERE c.mandate_id = $1
LIMIT 1
