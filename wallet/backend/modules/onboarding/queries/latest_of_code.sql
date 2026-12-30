-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT j.version, j.country, j.kind, j.target_level FROM onboarding.journey AS j
WHERE j.code = $1 ORDER BY j.version DESC LIMIT 1
