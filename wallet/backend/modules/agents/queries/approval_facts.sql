-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.suitability_passed, a.contract_accepted_at IS NOT NULL AND a.contract_version = $2,
    EXISTS (SELECT FROM agents.visit AS v WHERE v.agent_row = a.row_id AND v.kind = 'approval'
        AND v.result = 'passed'),
    false
FROM agents.agent AS a WHERE a.row_id = $1
LIMIT 1
