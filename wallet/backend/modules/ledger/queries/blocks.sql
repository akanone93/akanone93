-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.block_no, b.first_journal, b.last_journal, b.journals, b.root, b.previous, b.key_name,
    b.signature
FROM ledger.block AS b WHERE b.block_no BETWEEN $1 AND $2 ORDER BY b.block_no LIMIT 100
