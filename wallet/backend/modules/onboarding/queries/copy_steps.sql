-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO onboarding.step (application_id, code, status, done_at, valid_until)
SELECT DISTINCT ON (s.code) $1, s.code, 'done', s.done_at, s.valid_until
FROM onboarding.step AS s JOIN onboarding.application AS a ON a.id = s.application_id
WHERE a.party_id = $2 AND a.state = 'completed' AND s.status = 'done'
  AND s.valid_until > transaction_timestamp()
ORDER BY s.code, s.done_at DESC
ON CONFLICT (application_id, code) DO NOTHING
