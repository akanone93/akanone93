-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE staff.session AS s SET ended_at = transaction_timestamp()
WHERE s.person_id = $1 AND s.ended_at IS NULL
    AND (s.ends_at <= transaction_timestamp()
        OR s.started_at + $2::integer * interval '1 second' <= transaction_timestamp()
        OR s.last_seen_at + $3::integer * interval '1 second' <= transaction_timestamp())
RETURNING s.id
