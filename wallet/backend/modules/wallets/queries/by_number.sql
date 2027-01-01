-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.id FROM wallet.wallet AS w WHERE w.number = $1
LIMIT 1
