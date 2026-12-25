-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.party_id, d.payee_id, d.amount, d.currency, d.movement_type
FROM transfer.prepared d WHERE d.quote_id = $1
LIMIT 1
