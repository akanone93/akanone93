-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.payout_id::text, p.wallet_id, p.account_ref, p.currency, p.amount_minor,
    array_to_string(t.approved_by, ',')
FROM agents.termination_payout AS p JOIN agents.termination AS t ON t.agent_row = p.agent_row
WHERE p.agent_row = $1 AND p.state = 'sending'
ORDER BY p.payout_id
LIMIT 100
