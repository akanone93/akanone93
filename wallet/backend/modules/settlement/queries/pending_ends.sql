-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Ends that the register of the guard has not confirmed.
SELECT a.counterparty, a.destination_id FROM settlement.payout_account a
WHERE a.guard_pending ORDER BY a.counterparty, a.destination_id LIMIT 100
