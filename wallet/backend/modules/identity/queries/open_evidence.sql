-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT a.party_id, e.person_copy
FROM identity.evidence AS e JOIN identity.approval AS a ON a.id = e.approval_id
WHERE e.approval_id = $1 AND e.open_for = $2
    AND e.used_at > transaction_timestamp() - interval '24 hours'
LIMIT 1
