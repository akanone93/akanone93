-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.attempt SET passed = passed + 1
WHERE key = $1 AND day = to_date($2, 'YYYY-MM-DD') AND kind = $3 AND passed < count
