-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT count(*) FROM identity.recovery_confirmation
WHERE confirmer = $1 AND at > transaction_timestamp() - interval '24 hours'
LIMIT 1
