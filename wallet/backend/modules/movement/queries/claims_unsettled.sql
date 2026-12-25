-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_id FROM movement.claim_settling
WHERE NOT done AND movement_id > $1
ORDER BY movement_id
LIMIT $2
