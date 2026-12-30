-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.call AS c SET used_at = transaction_timestamp(), staff_id = $2,
    open_until = transaction_timestamp() + make_interval(secs => $3::bigint)
WHERE c.code_hash = $1 AND c.used_at IS NULL AND c.code_until > transaction_timestamp()
RETURNING c.id, c.party_id
