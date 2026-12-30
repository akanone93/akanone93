-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, state FROM identity.recovery
WHERE party_id = $1 AND state IN ('proving', 'waiting', 'review', 'ready')
LIMIT 1
