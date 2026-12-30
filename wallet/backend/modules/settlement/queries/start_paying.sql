-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch SET state = 'paying', attempt = attempt + 1, movement_id = NULL
WHERE id = $1 AND state = 'approved'
