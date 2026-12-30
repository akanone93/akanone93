-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch SET state = $2, decided_by = 'rule', hold_reason = NULL
WHERE id = $1 AND state = 'closed'
