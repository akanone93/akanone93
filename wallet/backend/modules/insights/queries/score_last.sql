-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.score, v.scale, v.as_of::text, v.factor_codes FROM insight.score_view AS v
WHERE v.party_id = $1 AND v.state = 'shown' AND v.score IS NOT NULL
ORDER BY v.asked_at DESC LIMIT 1
