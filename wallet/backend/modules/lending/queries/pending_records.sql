-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT b.loan_id, b.period, b.number, b.borrower, b.content
FROM lending.bureau_record AS b
WHERE b.state = 'pending' AND (b.loan_id, b.period) > ($1, $2)
    AND NOT EXISTS (SELECT 1 FROM lending.removal AS r WHERE r.loan_id = b.loan_id)
ORDER BY b.loan_id, b.period LIMIT $3
