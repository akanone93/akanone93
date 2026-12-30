-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.movement_link (quote_id, movement_id)
SELECT d.quote_id, $2 FROM transfer.prepared d WHERE d.quote_id = $1
ON CONFLICT DO NOTHING
