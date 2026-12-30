-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.block_no, b.root FROM ledger.block AS b ORDER BY b.block_no DESC LIMIT 1
