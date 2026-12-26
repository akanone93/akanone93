-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT c.loan_id, c.notice_on::text, l.borrower, c.told FROM lending.cancellation AS c
    JOIN lending.loan AS l ON l.id = c.loan_id
WHERE NOT c.told OR (c.state = 'lapsed' AND NOT c.told_after)
ORDER BY c.loan_id, c.notice_on LIMIT $1
