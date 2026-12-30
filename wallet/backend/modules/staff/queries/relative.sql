-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.confirmed_by IS NOT NULL FROM staff.relative AS r
WHERE r.person_id = $1 AND r.party_id = $2
LIMIT 1
