-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT b.block_no, b.place, b.journal_id,
    ledger.journal_text(b.journal_id, b.business_date)
FROM ledger.block_journal AS b WHERE b.block_no BETWEEN $1 AND $2
ORDER BY b.block_no, b.place LIMIT 100000
