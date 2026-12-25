-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.payout_account (counterparty, destination_id, party_id)
VALUES ($1, $2, $3)
ON CONFLICT (counterparty, destination_id) DO UPDATE SET ended = false, returned = false,
    registered_at = clock_timestamp()
WHERE NOT settlement.payout_account.guard_pending
