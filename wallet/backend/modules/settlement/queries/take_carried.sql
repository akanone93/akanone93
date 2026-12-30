-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH taken AS (UPDATE settlement.batch SET carried_into = $1
    WHERE counterparty = $2 AND currency = $3 AND state = 'carried' AND carried_into IS NULL
    RETURNING payout + charge + carried_out AS amount)
SELECT (coalesce(sum(t.amount), 0) + coalesce((SELECT p.float_kept FROM settlement.batch b
    JOIN settlement.batch p ON p.counterparty = b.counterparty AND p.currency = b.currency
        AND p.number = b.number - 1
    WHERE b.id = $1), 0))::bigint FROM taken t
