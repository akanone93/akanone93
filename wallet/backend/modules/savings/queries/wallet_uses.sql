-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT x.kind, x.id::text, x.next FROM (
    SELECT 'goal' AS kind, g.id, 'savings.CloseGoal' AS next FROM savings.goal AS g
    WHERE g.pot_wallet = $1 AND g.state <> 'closed'
    UNION
    SELECT 'rule', r.goal_id, 'savings.EndRule' FROM savings.rule AS r
    WHERE r.source_wallet = $1 AND r.state IN ('active', 'paused')
    UNION
    SELECT 'deposit', d.id, 'savings.CloseDeposit' FROM savings.deposit AS d
    WHERE d.source_wallet = $1 AND d.state IN ('opening', 'open', 'closing', 'matured')
    UNION
    SELECT 'policy', p.id, 'savings.CancelPolicy' FROM savings.policy AS p
    WHERE p.source_wallet = $1 AND p.state IN ('buying', 'active')
    UNION
    SELECT 'group', g.id, 'savings.LeaveGroup' FROM savings."group" AS g
    WHERE g.wallet_id = $1 AND g.state IN ('forming', 'active', 'closing')
) AS x ORDER BY x.kind, x.id LIMIT 100
