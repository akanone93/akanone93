-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO movement.quote_reference (quote_id, reference)
SELECT $1, $2 FROM movement.quote AS q WHERE q.id = $1 AND q.movement_type <> 'network_debit'
RETURNING true
