-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT x.kind, x.id, x.next FROM (
    SELECT 'outlet' AS kind, o.outlet_id AS id, 'agent.Terminate' AS next
    FROM agents.outlet AS o JOIN agents.agent AS a ON a.row_id = o.agent_row
    WHERE o.float_wallet_id = $1 AND a.state NOT IN ('terminating', 'terminated')
    UNION ALL
    SELECT 'deposit', a.party_id, 'agent.Terminate' FROM agents.agent AS a
    WHERE a.deposit_wallet_id = $1 AND a.state NOT IN ('terminating', 'terminated')
) AS x ORDER BY x.kind, x.id LIMIT 100
