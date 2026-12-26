-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.loan_id, l.borrower FROM lending.removal AS r
    JOIN lending.loan AS l ON l.id = r.loan_id
WHERE NOT r.sent ORDER BY r.loan_id LIMIT $1
