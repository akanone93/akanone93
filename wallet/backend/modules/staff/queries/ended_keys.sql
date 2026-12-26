-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The keys that have ended, for every part to take them away too (STF-020).
SELECT c.person_id, c.credential_id, c.public_key FROM staff.credential AS c
WHERE c.state = 'ended'
ORDER BY c.id
LIMIT 100001
