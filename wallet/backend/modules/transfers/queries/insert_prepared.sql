-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.prepared (quote_id, party_id, payee_id, check_id, confirmed,
    movement_type, amount, currency)
SELECT $1, $2, $3, $4, $5, $6, $7, $8
WHERE NOT EXISTS (SELECT 1 FROM transfer.prepared d WHERE d.quote_id = $1)
ON CONFLICT (quote_id) DO NOTHING
