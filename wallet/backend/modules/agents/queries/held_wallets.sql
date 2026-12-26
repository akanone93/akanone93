-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.float_wallet_id FROM agents.agent AS a
JOIN agents.outlet AS o ON o.agent_row = a.row_id
WHERE a.party_id = $1 AND a.state <> 'terminated' AND o.float_wallet_id IS NOT NULL
UNION ALL
SELECT a.deposit_wallet_id FROM agents.agent AS a
WHERE a.party_id = $1 AND a.state <> 'terminated' AND a.deposit_wallet_id IS NOT NULL
LIMIT 200
