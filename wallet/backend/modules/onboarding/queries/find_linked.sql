-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, party_id FROM onboarding.application
WHERE bank_hash = $1 AND state IN ('approved', 'completed')
LIMIT 1
