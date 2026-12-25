-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.journal_id, ledger.journal_text(w.journal_id, w.business_date)
FROM (SELECT u.journal_id, u.business_date, u.posted_at FROM ledger.unsealed AS u
    WHERE NOT EXISTS (SELECT FROM ledger.pending_line AS p WHERE p.journal_id = u.journal_id)
    ORDER BY u.posted_at, u.journal_id LIMIT $1) AS w
ORDER BY w.posted_at, w.journal_id
