-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Ends an account; the register of the guard still has to.
UPDATE settlement.payout_account SET ended = true, guard_pending = true
WHERE counterparty = $1 AND destination_id = $2
