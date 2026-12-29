-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.data_review SET rating = $2, due_on = since + $3::integer,
    state = CASE WHEN since + $3::integer > due_on THEN 'scheduled' ELSE state END
WHERE party_id = $1 AND state IN ('scheduled', 'reminded')
