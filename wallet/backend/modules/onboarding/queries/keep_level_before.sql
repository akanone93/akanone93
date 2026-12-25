-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The level before the first try to set the new one; a repeat reads what was kept.
UPDATE onboarding.application SET level_before = coalesce(level_before, $2)
WHERE id = $1 AND state = 'approved' AND expires_at > transaction_timestamp()
RETURNING level_before
