-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.party_id, e.currency, e.state, r.documents, r.prepared_by, r.approved_by, r.change_id
FROM wallet.estate AS e
JOIN wallet.estate_release AS r ON r.estate_id = e.id
WHERE e.id = $1
ORDER BY r.number DESC
LIMIT 1
