-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The owner of an account and whether it has ended.
SELECT a.party_id, a.ended FROM settlement.payout_account a WHERE a.counterparty = $1 AND a.destination_id = $2
LIMIT 1
