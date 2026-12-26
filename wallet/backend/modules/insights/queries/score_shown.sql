-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE insight.score_view SET state = 'shown', score = $3, scale = $4, as_of = $5::text::date,
    factor_codes = $6
WHERE caller = $1 AND key = $2 AND state = 'asked'
RETURNING state
