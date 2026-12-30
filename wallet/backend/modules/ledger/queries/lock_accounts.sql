-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The function locks the balances in this order. The locking clause has nothing of its own to lock.
SELECT l.id FROM ledger.lock_accounts($1) AS l (id) ORDER BY l.id FOR UPDATE
