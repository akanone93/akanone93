-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT j.code, j.version, j.steps FROM onboarding.journey AS j
WHERE j.country = $1 AND j.kind = $2 AND j.target_level = $3
  AND j.effective_from <= to_date($4, 'YYYY-MM-DD')
ORDER BY j.effective_from DESC, j.version DESC, j.code LIMIT 1
