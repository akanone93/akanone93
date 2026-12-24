-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state, blocked_by, reason, read_until, cooling_off_until FROM identity.access
WHERE party_id = $1
LIMIT 1
