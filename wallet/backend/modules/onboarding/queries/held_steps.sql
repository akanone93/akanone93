-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The steps of completed applications of a person that are still valid.
SELECT s.code FROM onboarding.step AS s
JOIN onboarding.application AS a ON a.id = s.application_id
WHERE a.party_id = $1 AND a.state = 'completed' AND s.status = 'done'
    AND s.valid_until > transaction_timestamp()
LIMIT 300
