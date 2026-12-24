-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.root FROM ledger.block AS b WHERE b.block_no = $1 LIMIT 1
