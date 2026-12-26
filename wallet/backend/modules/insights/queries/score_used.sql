-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM insight.score_view AS v
WHERE v.party_id = $1 AND v.month = $2::text::date
    AND (v.state = 'shown'
        OR (v.state = 'asked' AND v.asked_at > $3::text::timestamptz - interval '2 minutes')) LIMIT 1
