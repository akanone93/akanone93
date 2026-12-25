-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT j.steps FROM onboarding.journey AS j WHERE j.code = $1 AND j.version = $2
LIMIT 1
