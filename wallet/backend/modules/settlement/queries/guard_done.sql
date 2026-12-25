-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The register of the guard has ended the entry.
UPDATE settlement.payout_account SET guard_pending = false
WHERE counterparty = $1 AND destination_id = $2 AND guard_pending
