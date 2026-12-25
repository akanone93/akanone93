-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.trusted_person SET state = 'leaving',
    ends_at = transaction_timestamp() + make_interval(secs => $2::bigint), next_above = $3, next_also = $4
WHERE relation_id = $1 AND state = 'active'
RETURNING ends_at
