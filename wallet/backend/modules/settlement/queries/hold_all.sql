-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch SET state = 'held', decided_by = NULL, first_signer = NULL,
    second_signer = NULL, hold_reason = 'suspended'
WHERE counterparty = $1 AND state IN ('closed', 'approved')
RETURNING id
