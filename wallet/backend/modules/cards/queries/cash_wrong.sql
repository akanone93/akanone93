-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.cash_tries SET wrong = wrong + 1 WHERE kind = $1 AND who = $2
