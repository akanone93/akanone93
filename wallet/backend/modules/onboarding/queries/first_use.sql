-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE onboarding.application SET first_used = true
WHERE party_id = $1 AND state = 'completed' AND outlet IS NOT NULL AND NOT first_used
RETURNING id, outlet
