-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.movement_id FROM transfer.remittance r
WHERE r.state = 'returned' AND r.movement_id > $1
    AND NOT EXISTS (SELECT 1 FROM transfer.remit_return d WHERE d.movement_id = r.movement_id)
ORDER BY r.movement_id
LIMIT $2
