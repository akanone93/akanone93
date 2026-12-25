-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM onboarding.application AS a
WHERE a.token_hash = $1 AND a.device = $2
  AND a.state NOT IN ('completed', 'refused', 'abandoned', 'expired')
LIMIT 1
