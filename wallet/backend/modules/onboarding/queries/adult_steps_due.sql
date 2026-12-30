-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM onboarding.application AS a
WHERE a.party_id = $1 AND a.kind = 'minor' AND a.state = 'completed' AND a.adult_on <= $2::text::date
    AND NOT EXISTS (SELECT 1 FROM onboarding.application AS b
        WHERE b.party_id = $1 AND b.kind <> 'minor' AND b.state = 'completed')
LIMIT 1
