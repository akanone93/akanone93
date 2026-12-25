-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET adult_on = ($2::text::date + make_interval(years => $3))::date
WHERE id = $1 AND kind = 'minor' AND adult_on IS NULL
