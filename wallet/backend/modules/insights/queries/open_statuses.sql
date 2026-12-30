-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id, s.state, s.consent_record_id,
    to_char(s.erase_due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    coalesce(s.erase_due_at <= transaction_timestamp() + make_interval(secs => $2::integer), false)
FROM insight.status AS s WHERE s.state <> 'off' AND s.party_id > $1
ORDER BY s.party_id LIMIT $3
