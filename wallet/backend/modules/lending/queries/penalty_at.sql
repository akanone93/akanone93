-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT p.fraction::text, p.total FROM lending.penalty AS p
WHERE p.loan_id = $1 AND p.business_date <= $2::text::date
ORDER BY p.number DESC LIMIT 1
