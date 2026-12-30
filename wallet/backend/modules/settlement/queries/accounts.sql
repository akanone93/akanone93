-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.destination_id, a.party_id FROM settlement.payout_account a
WHERE a.counterparty = $1 AND NOT a.ended AND NOT a.returned
ORDER BY a.registered_at DESC LIMIT 20
