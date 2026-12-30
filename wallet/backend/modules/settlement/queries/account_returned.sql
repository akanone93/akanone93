-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.payout_account SET returned = true
WHERE counterparty = $1 AND destination_id = $2
