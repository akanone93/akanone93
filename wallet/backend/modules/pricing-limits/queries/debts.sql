-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT party, owed FROM pricing.debts WHERE party = ANY($1) AND currency = $2
ORDER BY party
LIMIT 1000
