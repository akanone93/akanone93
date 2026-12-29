-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id, l.borrower FROM lending.loan AS l
WHERE l.id > $1 AND l.disbursed_on < ($2 || '-01')::date + interval '1 month'
    AND (l.state IN ('active', 'overdue', 'restructured', 'written_off') OR (l.state = 'repaid'
        AND NOT EXISTS (SELECT 1 FROM lending.bureau_record AS b WHERE b.loan_id = l.id
            AND b.content::jsonb->>'state' = 'repaid')))
    AND NOT EXISTS (SELECT 1 FROM lending.removal AS r WHERE r.loan_id = l.id)
    AND NOT EXISTS (SELECT 1 FROM lending.bureau_record AS b
        WHERE b.loan_id = l.id AND b.period = $2)
ORDER BY l.id LIMIT $3
