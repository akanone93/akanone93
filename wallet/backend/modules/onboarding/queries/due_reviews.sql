-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.state = 'overdue', r.due_on < $1::text::date - $3::integer
FROM onboarding.data_review AS r
WHERE r.state <> 'done' AND r.due_on <= $1::text::date + $2::integer
    AND (r.state = 'scheduled'
        OR (r.state = 'reminded' AND r.due_on < $1::text::date - $3::integer)
        OR (r.state = 'overdue' AND r.lowered_to IS NOT NULL AND NOT r.lowered
            AND (r.asked_at IS NULL
                OR r.asked_at <= transaction_timestamp() - $4::bigint * interval '1 millisecond')))
-- What was never tried comes first.
ORDER BY r.asked_at NULLS FIRST, r.id LIMIT $5
