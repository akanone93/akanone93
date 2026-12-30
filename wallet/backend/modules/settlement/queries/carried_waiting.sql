-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (coalesce(sum(b.payout + b.charge + b.carried_out), 0) + coalesce((SELECT p.float_kept
    FROM settlement.batch p WHERE p.counterparty = $1 AND p.currency = $2 AND p.state <> 'open'
    ORDER BY p.number DESC LIMIT 1), 0))::bigint FROM settlement.batch b
WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'carried' AND b.carried_into IS NULL
LIMIT 1
