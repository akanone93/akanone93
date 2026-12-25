-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.verification SET result = $2, reasons = $3, differences = $4,
    finished_at = date_trunc('milliseconds', clock_timestamp())
WHERE id = $1 AND result IN ('requested', 'not_available')
