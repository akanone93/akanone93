-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT l.account_id FROM ledger.block_journal AS b
JOIN ledger.line AS l ON l.journal_id = b.journal_id AND l.business_date = b.business_date
WHERE b.block_no = $1 LIMIT 1000000
