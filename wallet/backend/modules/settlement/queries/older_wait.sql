-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- After an end no other account is used before its owner has confirmed it again.
UPDATE settlement.payout_account SET returned = true
WHERE counterparty = $1 AND destination_id <> $2 AND NOT ended
