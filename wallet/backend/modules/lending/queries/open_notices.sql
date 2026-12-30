-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.application_id, n.version, a.borrower, n.documents::text
FROM lending.notice AS n JOIN lending.application AS a ON a.id = n.application_id
WHERE NOT n.sent AND ($1 = '' OR n.application_id = $1)
ORDER BY n.application_id, n.version LIMIT $2
