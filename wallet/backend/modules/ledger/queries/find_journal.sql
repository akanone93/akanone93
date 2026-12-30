-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT j.id, j.source_key, j.movement_id, j.rule, j.kind, j.reverses,
    to_char(j.business_date, 'YYYY-MM-DD'), to_char(j.value_date, 'YYYY-MM-DD'),
    (extract(epoch FROM j.posted_at) * 1000)::bigint, b.block_no
FROM ledger.journal_key AS k
JOIN ledger.journal AS j ON j.id = k.journal_id AND j.business_date = k.business_date
LEFT JOIN ledger.block_journal AS b ON b.journal_id = j.id AND b.business_date = j.business_date
WHERE k.journal_id = $1 LIMIT 1
