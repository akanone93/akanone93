-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- What is tied to a wallet (WAL-080): its kind, its ID and what frees the wallet.
SELECT 'loan', l.id, CASE WHEN l.auto_source = $1 AND l.auto_state <> 'off'
    THEN 'lending.SetAutoRepayment' ELSE 'wait' END
FROM lending.loan AS l
WHERE (l.auto_source = $1 AND l.auto_state <> 'off' AND l.state NOT IN ('repaid', 'cancelled'))
    OR (l.payout_target = $1 AND l.state IN ('accepted', 'disbursing'))
ORDER BY l.id LIMIT 100
