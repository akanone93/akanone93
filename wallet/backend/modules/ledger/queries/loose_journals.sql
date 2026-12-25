-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT j.id FROM ledger.journal AS j
WHERE NOT EXISTS (SELECT FROM ledger.block_journal AS b
        WHERE b.journal_id = j.id AND b.business_date = j.business_date AND b.block_no >= 1)
    AND NOT EXISTS (SELECT FROM ledger.unsealed AS u
        WHERE u.journal_id = j.id AND u.business_date = j.business_date)
UNION
SELECT l.journal_id FROM ledger.line AS l
WHERE NOT EXISTS (SELECT FROM ledger.journal AS j
    WHERE j.id = l.journal_id AND j.business_date = l.business_date)
UNION
SELECT u.journal_id FROM ledger.unsealed AS u
WHERE NOT EXISTS (SELECT FROM ledger.journal AS j
    WHERE j.id = u.journal_id AND j.business_date = u.business_date)
LIMIT 100
