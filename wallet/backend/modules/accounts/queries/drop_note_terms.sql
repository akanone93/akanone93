-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
DELETE FROM accounts.term WHERE entry_id = $1 AND party_id = $2 AND source = 'note'
