-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet SET state = 'suspended', reason_code = $2, state_until = NULL, lifted_by = NULL,
    suspended_with_agent = true
WHERE agent_row = $1 AND state NOT IN ('suspended', 'closed') RETURNING outlet_id
