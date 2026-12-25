-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO transfer.completed (quote_id)
SELECT l.quote_id FROM transfer.movement_link l WHERE l.quote_id = $1 AND l.movement_id = $2
ON CONFLICT (quote_id) DO NOTHING
