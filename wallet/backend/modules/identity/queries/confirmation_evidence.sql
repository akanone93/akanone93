-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT evidence FROM identity.recovery_confirmation
WHERE recovery_id = $1 AND kind = 'agent'
LIMIT 1
