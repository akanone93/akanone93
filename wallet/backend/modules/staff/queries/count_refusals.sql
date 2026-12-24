-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM staff.refusal AS r
WHERE r.person_id = $1 AND r.at > transaction_timestamp() - interval '10 minutes'
    AND r.reason <> 'TOO_MANY_TRIES'
LIMIT 1
