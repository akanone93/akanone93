-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT jsonb_build_object('sender', a.sender, 'currency', a.currency, 'wallet', a.wallet,
    'left', a.amount - transfer.returned(a.movement_id)
        -- The return of this very recall does not count against its own repeat.
        + coalesce((SELECT p.amount FROM transfer.money_back b
            JOIN transfer.prepared p ON p.quote_id = b.quote_id
            WHERE b.quote_id = $3 AND b.origin_movement_id = a.movement_id
                AND NOT b.released), 0))::text
FROM transfer.arrival a WHERE a.movement_id = $1 AND a.receiver = $2
LIMIT 1
