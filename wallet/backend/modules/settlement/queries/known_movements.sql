-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM jsonb_array_elements_text($3::text::jsonb) AS w (movement)
WHERE EXISTS (SELECT 1 FROM settlement.batch b
        WHERE b.counterparty = $1 AND b.currency = $2 AND w.movement = ANY (b.movements))
    OR EXISTS (SELECT 1 FROM settlement.payout p JOIN settlement.batch b ON b.id = p.batch_id
        WHERE p.movement_id = w.movement AND b.counterparty = $1 AND b.currency = $2)
LIMIT 1
