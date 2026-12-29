-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.content, v.state, v.score, v.scale, v.as_of::text, v.factor_codes,
    v.asked_at > $3::text::timestamptz - interval '2 minutes'
FROM insight.score_view AS v WHERE v.caller = $1 AND v.key = $2 LIMIT 1
