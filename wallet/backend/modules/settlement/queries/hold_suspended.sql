-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch b SET state = 'held', decided_by = NULL, first_signer = NULL,
    second_signer = NULL, hold_reason = 'suspended'
WHERE b.counterparty = $1 AND b.state IN ('closed', 'approved')
    AND EXISTS (SELECT 1 FROM settlement.counterparty c WHERE c.counterparty = b.counterparty
        AND c.currency = b.currency AND c.suspended)
RETURNING b.id
