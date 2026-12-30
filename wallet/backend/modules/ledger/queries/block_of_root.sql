-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.block_no FROM ledger.block AS b WHERE b.root = $1 LIMIT 1
