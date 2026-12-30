-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, expires_at FROM identity.recovery_confirmation
WHERE recovery_id = $1 AND confirmer = $2
LIMIT 1
