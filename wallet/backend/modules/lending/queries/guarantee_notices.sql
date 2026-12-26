-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT n.id::text, n.loan_id, g.guarantor_party_id, n.code
FROM lending.guarantee_notice AS n JOIN lending.guarantee AS g ON g.id = n.guarantee_id
WHERE NOT n.sent ORDER BY n.id LIMIT $1
