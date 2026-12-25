-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET adult_asked = true
WHERE id IN (SELECT a.id FROM onboarding.application AS a
        WHERE a.adult_on <= $1::text::date AND NOT a.adult_asked AND a.state = 'completed'
        ORDER BY a.adult_on LIMIT $2)
    AND NOT adult_asked
RETURNING party_id
