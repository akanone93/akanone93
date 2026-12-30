-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT b.quote_id FROM transfer.money_back b
WHERE b.origin_movement_id = $1 AND NOT b.released AND b.expires_at <= transaction_timestamp()
    AND NOT EXISTS (SELECT 1 FROM transfer.movement_link l WHERE l.quote_id = b.quote_id)
LIMIT 100
