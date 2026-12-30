-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('code', j.code, 'version', j.version, 'country', j.country,
    'kind', j.kind, 'level', j.target_level, 'steps', j.steps::json,
    'from', to_char(j.effective_from, 'YYYY-MM-DD'))::text
FROM onboarding.journey AS j
WHERE j.country = coalesce($1, j.country) AND j.kind = coalesce($2, j.kind)
  AND (j.code, j.version) > ($3, $4)
ORDER BY j.code, j.version LIMIT $5
