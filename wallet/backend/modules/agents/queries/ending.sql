-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.row_id, a.party_id, coalesce(t.approval_no, 0),
    array_to_string(coalesce(t.approved_by, '{}'), ','),
    coalesce(t.account_ref = a.payout_account_ref, false), t.account_ref, a.deposit_wallet_id,
    a.deposit_returned_at IS NOT NULL
FROM agents.agent AS a LEFT JOIN agents.termination AS t ON t.agent_row = a.row_id
WHERE a.state = 'terminating' AND a.row_id > $1
ORDER BY a.row_id
LIMIT $2
