-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH taken AS (UPDATE settlement.batch SET carried_into = $1
    WHERE counterparty = $2 AND currency = $3 AND state = 'carried' AND carried_into IS NULL
    RETURNING payout + charge + carried_out AS amount)
SELECT coalesce(sum(t.amount), 0)::bigint FROM taken t
