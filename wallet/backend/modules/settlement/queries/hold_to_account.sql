-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Holds what waits to be paid to an account.
UPDATE settlement.batch SET state = 'held', decided_by = NULL, first_signer = NULL,
    second_signer = NULL, hold_reason = 'account_ended'
WHERE counterparty = $1 AND state IN ('closed', 'approved') AND pay_to IS DISTINCT FROM 'wallet'
RETURNING id
