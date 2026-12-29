-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT evidence FROM identity.recovery_review
WHERE recovery_id = $1 AND allowed
LIMIT 1
