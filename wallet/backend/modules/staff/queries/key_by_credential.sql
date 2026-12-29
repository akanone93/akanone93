-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.person_id, c.public_key, c.model, c.thumbprint
FROM staff.credential AS c WHERE c.credential_id = $1 AND c.state = 'active'
    AND (NOT c.by_ceremony
        OR (transaction_timestamp() AT TIME ZONE 'UTC')::date BETWEEN c.first_day AND c.last_day)
LIMIT 1
